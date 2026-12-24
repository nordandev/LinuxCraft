// Made by Nordan
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const MAX_OVERRIDE: u64 = 64 * 1024;
const MAX_RECORD: u64 = 1024 * 1024;

// "newer" names exist in stable Flatpak from 1.16. Older versions reject them.
struct Rule {
    name: &'static str,
    key: &'static str,
    flag: &'static str,
    tokens: &'static [&'static str],
    newer: &'static [&'static str],
    note: &'static str,
}

#[rustfmt::skip]
const fn rule(name: &'static str, key: &'static str, flag: &'static str, tokens: &'static [&'static str], newer: &'static [&'static str], note: &'static str) -> Rule {
    Rule { name, key, flag, tokens, newer, note }
}

const FILES: &str = "filesystems";

#[rustfmt::skip]
const RULES: &[Rule] = &[
    rule("no-network", "shared", "--unshare", &["network"], &[], "Block direct network access."),
    rule("no-files", FILES, "--nofilesystem", &["host:reset"], &[], "Remove direct access to your files. The app keeps its own data folder and files you pick in a dialog. Themes can change."),
    rule("no-devices", "devices", "--nodevice", &["all", "dri", "kvm", "shm"], &["input", "usb"], "Block direct device access. This disables GPU acceleration and can stop games, webcams and controllers."),
    rule("no-audio", "sockets", "--nosocket", &["pulseaudio"], &[], "Block sound and direct microphone access."),
    rule("no-x11", "sockets", "--nosocket", &["x11", "fallback-x11"], &[], "Block X11. Apps without Wayland support cannot open."),
    rule("no-bus", "sockets", "--nosocket", &["session-bus", "system-bus"], &[], "Block unfiltered D-Bus access. Access to individual services stays."),
    rule("no-keys", "sockets", "--nosocket", &["ssh-auth", "pcsc"], &["gpg-agent"], "Block SSH and GPG agents and smart cards."),
    rule("no-printing", "sockets", "--nosocket", &["cups"], &[], "Block direct printer access."),
    rule("no-bluetooth", "features", "--disallow", &["bluetooth"], &[], "Block Bluetooth sockets."),
    rule("no-debug", "features", "--disallow", &["devel"], &[], "Block debugging system calls."),
];

/// Input: `APP_ID RESTRICTION [RESTRICTION ...]` or `undo APP_ID`.
pub fn preview(input: &str) -> Result<String, String> {
    let request = parse(input)?;
    Host::detect()?.preview(&request)
}

/// The caller must recheck the preview and get confirmation first.
pub fn apply(input: &str) -> Result<(), String> {
    let request = parse(input)?;
    println!("{}", Host::detect()?.apply(&request)?);
    Ok(())
}

struct Request {
    app: String,
    // Empty means undo.
    rules: Vec<&'static Rule>,
}

fn parse(input: &str) -> Result<Request, String> {
    let help = || {
        let names: Vec<_> = RULES.iter().map(|r| r.name).collect();
        format!(
            "Enter a Flatpak app ID and restrictions, such as \"org.example.App no-network no-files\", or \"undo org.example.App\". Restrictions: {}.",
            names.join(", ")
        )
    };
    if input.len() > 512 || input.chars().any(char::is_control) {
        return Err(help());
    }
    let words: Vec<_> = input.split(' ').filter(|w| !w.is_empty()).collect();
    let (app, names) = match words.as_slice() {
        ["undo", app] => (*app, &[][..]),
        [app, names @ ..] if !names.is_empty() => (*app, names),
        _ => return Err(help()),
    };
    if !valid_app(app) {
        return Err(help());
    }
    if let Some(name) = names.iter().find(|n| RULES.iter().all(|r| r.name != **n)) {
        return Err(format!("Unknown restriction \"{name}\". {}", help()));
    }
    Ok(Request {
        app: app.into(),
        rules: RULES.iter().filter(|r| names.contains(&r.name)).collect(),
    })
}

// The ID is also a file name, so this check rejects separators, options and "global".
fn valid_app(app: &str) -> bool {
    app.len() <= 255
        && app.split('.').count() >= 3
        && app.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
}

#[derive(Serialize, Deserialize)]
struct Record {
    rules: Vec<String>,
    before: Option<String>,
    after: String,
}

type Runner = Box<dyn Fn(&[&str]) -> Result<String, String>>;

struct Host {
    overrides: PathBuf,
    state: PathBuf,
    run: Runner,
}

impl Host {
    fn detect() -> Result<Self, String> {
        let path = |key| {
            env::var_os(key)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let base = |key, fallback| {
            path(key)
                .or_else(|| path("HOME").map(|p| p.join(fallback)))
                .ok_or("No user folder is available.")
        };
        let user = match path("FLATPAK_USER_DIR") {
            Some(dir) => dir,
            None => base("XDG_DATA_HOME", ".local/share")?.join("flatpak"),
        };
        Ok(Self {
            overrides: user.join("overrides"),
            state: base("XDG_STATE_HOME", ".local/state")?.join("linuxcraft/sandbox"),
            // Pin the folder so Flatpak edits the same file this module saves for undo.
            run: Box::new(move |args| flatpak(&user, args)),
        })
    }

    fn current(&self, app: &str) -> Result<Option<String>, String> {
        load(&self.overrides.join(app), MAX_OVERRIDE)
    }

    fn record_path(&self, app: &str) -> PathBuf {
        self.state.join(format!("{app}.json"))
    }

    fn record(&self, app: &str) -> Result<Option<Record>, String> {
        let path = self.record_path(app);
        load(&path, MAX_RECORD)?
            .map(|text| serde_json::from_str(&text))
            .transpose()
            .map_err(|e| format!("Cannot read {}. {e}", path.display()))
    }

    fn undoable(&self, app: &str, current: Option<&str>) -> Result<Record, String> {
        let record = self
            .record(app)?
            .ok_or_else(|| format!("LinuxCraft has no sandbox profile to undo for {app}."))?;
        if current != Some(record.after.as_str()) {
            return Err(format!(
                "The override for {app} changed after LinuxCraft saved it. Undo would discard that change. Review {} yourself.",
                self.overrides.join(app).display()
            ));
        }
        Ok(record)
    }

    fn permissions(&self, app: &str) -> Result<String, String> {
        (self.run)(&["info", "--show-permissions", app])
    }

    fn command(&self, request: &Request) -> Result<Vec<String>, String> {
        let text = (self.run)(&["--version"])?;
        let version = version(&text).ok_or("Cannot read the Flatpak version.")?;
        if version < (1, 12, 4) {
            return Err("Sandbox profiles require Flatpak 1.12.4 or newer.".into());
        }
        let mut args = vec!["override".to_owned(), "--user".to_owned()];
        for rule in &request.rules {
            let newer = if version >= (1, 16, 0) {
                rule.newer
            } else {
                &[]
            };
            for token in rule.tokens.iter().chain(newer) {
                args.push(format!("{}={token}", rule.flag));
            }
        }
        args.push(request.app.clone());
        Ok(args)
    }

    fn preview(&self, request: &Request) -> Result<String, String> {
        let app = &request.app;
        let current = self.current(app)?;
        let file = self.overrides.join(app);
        let state = current.as_ref().map_or("none".into(), |text| {
            format!("SHA-256 {:x}", Sha256::digest(text))
        });
        if request.rules.is_empty() {
            let record = self.undoable(app, current.as_deref())?;
            return Ok(format!(
                "Undo the sandbox profile for {app}. The app can regain access that these restrictions blocked: {}.\n\n{} {}\nCurrent override: {state}\n\nRestart the app afterward.",
                record.rules.join(", "),
                if record.before.is_some() {
                    "Restore the earlier contents of"
                } else {
                    "Delete"
                },
                file.display()
            ));
        }
        let permissions = self.permissions(app)?;
        let mut text = format!("Restrict {app} for your account.\n");
        for rule in &request.rules {
            let found = granted(&permissions, rule);
            let found = if found.is_empty() {
                "nothing".into()
            } else {
                found.join(", ")
            };
            text.push_str(&format!(
                "\n{}: {} Allowed now: {found}.",
                rule.name, rule.note
            ));
        }
        let undo = match self.record(app)? {
            Some(record) if current.as_ref() == Some(&record.after) => format!(
                "Restrictions already set by LinuxCraft stay: {}. Undo removes them together with this change.",
                record.rules.join(", ")
            ),
            Some(_) => "The override changed outside LinuxCraft since the last profile. Undo will return to its current contents.".into(),
            None => "Undo will return to the current override.".into(),
        };
        text.push_str(&format!(
            "\n\nflatpak {}\n\nFile: {}\nCurrent override: {state}\n{undo}\n\nRestart the app afterward. This adds restrictions and keeps existing ones. Access you grant through portal dialogs, individual D-Bus services and options passed to flatpak run stay outside this profile. An app that needs blocked access can fail or lose features.",
            self.command(request)?.join(" "),
            file.display()
        ));
        Ok(text)
    }

    fn apply(&self, request: &Request) -> Result<String, String> {
        let app = &request.app;
        let before = self.current(app)?;
        if request.rules.is_empty() {
            let record = self.undoable(app, before.as_deref())?;
            self.restore(app, record.before.as_deref())?;
            fs::remove_file(self.record_path(app)).map_err(|e| {
                format!("The override was restored, but its undo data remains. {e}")
            })?;
            return Ok(format!(
                "Restored the earlier override for {app}. Restart the app."
            ));
        }
        self.permissions(app)?;
        let args = self.command(request)?;
        let (mut rules, original) = match self.record(app)? {
            Some(record) if before.as_ref() == Some(&record.after) => (record.rules, record.before),
            _ => (Vec::new(), before.clone()),
        };
        for rule in &request.rules {
            if !rules.iter().any(|name| name == rule.name) {
                rules.push(rule.name.into());
            }
        }
        // Check that undo data can be stored before changing anything.
        let failed = |e: std::io::Error| format!("Cannot save undo data. {e}");
        fs::create_dir_all(&self.state).map_err(failed)?;
        let mut file = tempfile::NamedTempFile::new_in(&self.state).map_err(failed)?;

        (self.run)(&args.iter().map(String::as_str).collect::<Vec<_>>())?;
        let after = self
            .current(app)?
            .ok_or("Flatpak reported success but saved no override.")?;
        let record = Record {
            rules,
            before: original,
            after,
        };
        let saved = serde_json::to_vec(&record)
            .map_err(std::io::Error::from)
            .and_then(|data| file.write_all(&data))
            .and_then(|()| file.as_file().sync_all())
            .and_then(|()| {
                file.persist(self.record_path(app))
                    .map(drop)
                    .map_err(|e| e.error)
            });
        if let Err(e) = saved {
            self.restore(app, before.as_deref())?;
            return Err(format!("{} The override was restored.", failed(e)));
        }

        let permissions = self
            .permissions(app)
            .map_err(|e| format!("The profile was saved but could not be checked. {e}"))?;
        let left: Vec<_> = request
            .rules
            .iter()
            .flat_map(|rule| granted(&permissions, rule))
            .collect();
        if !left.is_empty() {
            return Err(format!(
                "The profile was saved, but Flatpak still allows: {}. Enter \"undo {app}\" to remove the profile.",
                left.join(", ")
            ));
        }
        Ok(format!(
            "Saved and checked the profile for {app}. Restart the app. Enter \"undo {app}\" to remove the profile."
        ))
    }

    fn restore(&self, app: &str, text: Option<&str>) -> Result<(), String> {
        let path = self.overrides.join(app);
        let write = |text: &str| -> std::io::Result<()> {
            let mut file = tempfile::NamedTempFile::new_in(&self.overrides)?;
            file.write_all(text.as_bytes())?;
            file.as_file()
                .set_permissions(fs::symlink_metadata(&path)?.permissions())?;
            file.as_file().sync_all()?;
            file.persist(&path)?;
            Ok(())
        };
        text.map_or_else(|| fs::remove_file(&path), write)
            .map_err(|e| format!("Cannot restore {}. {e}", path.display()))
    }
}

fn flatpak(user: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("flatpak")
        .args(args)
        .env("LC_ALL", "C")
        .env("FLATPAK_USER_DIR", user)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Cannot run Flatpak. {e}"))?;
    if !output.status.success() {
        let error: String = String::from_utf8_lossy(&output.stderr)
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(400)
            .collect();
        return Err(format!("Flatpak failed. {}", error.trim()));
    }
    String::from_utf8(output.stdout).map_err(|_| "Flatpak returned invalid text.".into())
}

fn version(text: &str) -> Option<(u32, u32, u32)> {
    let mut parts = text
        .split_whitespace()
        .nth(1)?
        .split('.')
        .map(|part| part.parse().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

// Conditional permissions also list the plain name, so matching plain names covers both.
fn granted(permissions: &str, rule: &Rule) -> Vec<String> {
    permissions
        .lines()
        .skip_while(|line| *line != "[Context]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| line.strip_prefix(rule.key)?.strip_prefix('='))
        .unwrap_or_default()
        .split(';')
        .filter(|value| !value.is_empty() && !value.starts_with('!'))
        .filter(|value| {
            rule.key == FILES || rule.tokens.contains(value) || rule.newer.contains(value)
        })
        .map(str::to_owned)
        .collect()
}

fn load(path: &Path, limit: u64) -> Result<Option<String>, String> {
    let failed = |e: std::io::Error| format!("Cannot read {}. {e}", path.display());
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && meta.len() <= limit => (),
        Ok(_) => {
            return Err(format!(
                "{} must be a regular file of up to {} KiB.",
                path.display(),
                limit / 1024
            ));
        }
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(failed(e)),
    }
    let mut text = String::new();
    fs::File::open(path)
        .and_then(|file| file.take(limit).read_to_string(&mut text))
        .map_err(failed)?;
    Ok(Some(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "org.example.App";

    // The fake stores the flags it receives and derives permissions from them.
    fn host(root: &Path, version: &'static str) -> Host {
        let overrides = root.join("overrides");
        fs::create_dir_all(&overrides).unwrap();
        let file = overrides.join(APP);
        Host {
            overrides,
            state: root.join("state"),
            run: Box::new(move |args| {
                let text = fs::read_to_string(&file).unwrap_or_default();
                match args {
                    ["--version"] => Ok(format!("Flatpak {version}\n")),
                    ["info", "--show-permissions", APP] => Ok(format!(
                        "[Context]\nshared={}ipc;\nsockets=x11;cups;\n",
                        if text.contains("--unshare=network") {
                            ""
                        } else {
                            "network;"
                        }
                    )),
                    ["override", "--user", flags @ .., APP] => {
                        fs::write(&file, format!("{text}{}\n", flags.join("\n"))).unwrap();
                        Ok(String::new())
                    }
                    _ => Err("not installed".into()),
                }
            }),
        }
    }

    fn request(text: &str) -> Request {
        parse(text).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn input_is_constrained() {
        let ok = request("org.example.App  no-files no-network no-files");
        let names: Vec<_> = ok.rules.iter().map(|r| r.name).collect();
        assert_eq!(names, ["no-network", "no-files"]);
        assert!(request("undo org.example.App").rules.is_empty());
        for bad in [
            "",
            "undo",
            APP,
            "global no-network",
            "org.example no-network",
            "../../a.b.c no-network",
            "--user.a.b no-network",
            "org..App no-network",
            "org.example.App network",
            "org.example.App --share=network",
            "org.example.App no-network\nundo",
            "undo org.example.App no-network",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse(&format!("{APP} {}", "no-files ".repeat(80))).is_err());
    }

    #[test]
    fn commands_only_restrict_and_match_the_version() {
        let root = tempfile::tempdir().unwrap();
        let all: Vec<_> = RULES.iter().map(|r| r.name).collect();
        let all = request(&format!("{APP} {}", all.join(" ")));
        let new = host(root.path(), "1.16.0").command(&all).unwrap();
        for arg in &new[2..new.len() - 1] {
            assert!(
                ["--unshare=", "--no", "--disallow="]
                    .iter()
                    .any(|p| arg.starts_with(p)),
                "{arg}"
            );
        }
        let old = host(root.path(), "1.14.10").command(&all).unwrap();
        for token in ["--nodevice=input", "--nosocket=gpg-agent"] {
            assert!(new.iter().any(|a| a == token) && old.iter().all(|a| a != token));
        }
        assert!(host(root.path(), "1.12.3").command(&all).is_err());
    }

    #[test]
    fn permissions_come_from_the_context_section() {
        let text = "[Other]\nshared=network;\n[Context]\nsockets=!cups;x11;if:x11:!has-wayland;\nfilesystems=home;!host;xdg-download:ro;\n[Environment]\nshared=network;\n";
        let find = |name| granted(text, RULES.iter().find(|r| r.name == name).unwrap());
        assert!(find("no-network").is_empty() && find("no-printing").is_empty());
        assert_eq!(find("no-x11"), ["x11"]);
        assert_eq!(find("no-files"), ["home", "xdg-download:ro"]);
    }

    #[test]
    fn profiles_accumulate_and_undo_restores_the_original() {
        for original in [None, Some("[Context]\nsockets=!wayland;\n")] {
            let root = tempfile::tempdir().unwrap();
            let host = host(root.path(), "1.16.0");
            let file = host.overrides.join(APP);
            if let Some(text) = original {
                fs::write(&file, text).unwrap();
            }
            let network = request("org.example.App no-network");
            let review = host.preview(&network).unwrap();
            assert!(review.contains("Allowed now: network."));
            assert!(review.contains("override --user --unshare=network org.example.App"));
            assert_eq!(host.current(APP).unwrap().as_deref(), original);
            assert!(!host.state.exists());

            host.apply(&network).unwrap();
            assert_ne!(host.preview(&network).unwrap(), review);
            host.apply(&request("org.example.App no-audio")).unwrap();
            let undo = request("undo org.example.App");
            assert!(
                host.preview(&undo)
                    .unwrap()
                    .contains("no-network, no-audio")
            );
            host.apply(&undo).unwrap();
            assert_eq!(host.current(APP).unwrap().as_deref(), original);
            assert!(host.apply(&undo).is_err());
        }
    }

    #[test]
    fn outside_changes_survive() {
        let root = tempfile::tempdir().unwrap();
        let host = host(root.path(), "1.16.0");
        let undo = request("undo org.example.App");
        host.apply(&request("org.example.App no-network")).unwrap();
        let file = host.overrides.join(APP);
        let edited = fs::read_to_string(&file).unwrap() + "user edit\n";
        fs::write(&file, &edited).unwrap();
        assert!(host.preview(&undo).is_err() && host.apply(&undo).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), edited);

        host.apply(&request("org.example.App no-audio")).unwrap();
        host.apply(&undo).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), edited);
    }

    #[test]
    fn failures_are_reported() {
        let root = tempfile::tempdir().unwrap();
        let host = host(root.path(), "1.16.0");
        // The fake keeps X11 allowed, so the check after saving must fail and keep undo data.
        let error = host.apply(&request("org.example.App no-x11")).unwrap_err();
        assert!(error.contains("still allows: x11"));
        host.apply(&request("undo org.example.App")).unwrap();
        assert!(host.current(APP).unwrap().is_none());

        let missing = request("org.example.Missing no-network");
        assert!(host.preview(&missing).is_err() && host.apply(&missing).is_err());
        fs::create_dir(host.overrides.join(APP)).unwrap();
        assert!(
            host.preview(&request("org.example.App no-network"))
                .is_err()
        );
    }
}
