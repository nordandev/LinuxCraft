// Made by Nordan
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::{env, fs};

const RULES: &[(&str, &str)] = &[
    ("no-network", "net none"),
    ("no-audio", "nosound"),
    ("no-video", "novideo"),
];
const USAGE: &str = "Enter APP followed by no-network, no-audio or no-video. To remove an unchanged profile, enter undo APP.";

struct Profile {
    file: PathBuf,
    text: String,
    remove: bool,
    review: String,
}

fn render(app: &str, mask: usize) -> String {
    let mut text = format!("# Made by Nordan\n# LinuxCraft Firejail profile for {app}\n");
    for (index, (_, directive)) in RULES.iter().enumerate() {
        if mask & (1 << index) != 0 {
            text.push_str(directive);
            text.push('\n');
        }
    }
    text + &format!("include /etc/firejail/{app}.profile\n")
}

fn read_profile(path: &Path) -> Result<Option<String>, String> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && m.len() <= 256 * 1024 => fs::read_to_string(path)
            .map(Some)
            .map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => Err(format!("Expected a regular profile file at {path:?}.")),
    }
}

fn prepare(input: &str, config: &Path, system: &Path) -> Result<Profile, String> {
    let parts: Vec<_> = input.split_ascii_whitespace().collect();
    let (app, rules) = match parts.as_slice() {
        ["undo", app] => (*app, &[][..]),
        [app, rules @ ..] if !rules.is_empty() => (*app, rules),
        _ => return Err(USAGE.into()),
    };
    if app.len() > 80
        || !app
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        || !app
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.+".contains(&b))
    {
        return Err(USAGE.into());
    }
    let dir = config.join("linuxcraft");
    let profiles = dir.join("firejail");
    for path in [&dir, &profiles] {
        match fs::symlink_metadata(path) {
            Ok(m) if m.is_dir() => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            _ => return Err(format!("Expected a directory at {path:?}.")),
        }
    }
    let file = profiles.join(format!("{app}.profile"));
    let current = read_profile(&file)?;
    if rules.is_empty() {
        let text = current.ok_or("No LinuxCraft profile to remove.")?;
        if !(1..1 << RULES.len()).any(|mask| text == render(app, mask)) {
            return Err(
                "The profile was edited or belongs to another program. Keep it and check the file."
                    .into(),
            );
        }
        let review = format!(
            "Remove {file:?}.\n{text}\nCommands that specify this profile will stop working."
        );
        return Ok(Profile {
            file,
            text,
            remove: true,
            review,
        });
    }
    let mut mask = 0;
    for rule in rules {
        let pos = RULES.iter().position(|(key, _)| key == rule).ok_or(USAGE)?;
        mask |= 1 << pos;
    }
    if current.is_some() {
        return Err("A profile already exists. Review it before using undo.".into());
    }
    let base = read_profile(&system.join(format!("{app}.profile")))?
        .filter(|s| !s.trim().is_empty())
        .ok_or("Install the application's Firejail profile first.")?;
    let text = render(app, mask);
    let review = format!(
        "Create {file:?}.\n{text}\nBase profile SHA-256   {:x}\n\nUse Firejail with --profile pointing to this file when starting {app}. Normal launches stay unchanged. Check the installed profile and any included files before use. Settings may conflict or prevent the app from starting. Verify restrictions inside the sandbox. To remove this file enter undo {app}.",
        Sha256::digest(base.as_bytes())
    );
    Ok(Profile {
        file,
        text,
        remove: false,
        review,
    })
}

impl Profile {
    fn save(self) -> Result<(), String> {
        if self.remove {
            if read_profile(&self.file)?.as_ref() != Some(&self.text) {
                return Err("The profile changed. Review it again.".into());
            }
            return fs::remove_file(self.file).map_err(|e| e.to_string());
        }
        let dir = self.file.parent().ok_or("No profile directory.")?;
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
        tmp.write_all(self.text.as_bytes())
            .map_err(|e| e.to_string())?;
        tmp.as_file().sync_all().map_err(|e| e.to_string())?;
        tmp.persist_noclobber(&self.file)
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn plan(input: &str) -> Result<Profile, String> {
    let path = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let config = path("XDG_CONFIG_HOME")
        .or_else(|| path("HOME").map(|p| p.join(".config")))
        .ok_or("Cannot find your configuration folder.")?;
    prepare(input, &config, Path::new("/etc/firejail"))
}

pub fn preview(input: &str) -> Result<String, String> {
    Ok(plan(input)?.review)
}

pub fn apply(input: &str) -> Result<(), String> {
    plan(input)?.save()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_removes_a_generated_unmodified_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let check = |input| prepare(input, dir, dir);
        fs::write(dir.join("demo.profile"), "private-tmp\n").unwrap();
        let plan = check("demo no-network no-video").unwrap();
        let path = plan.file.clone();
        let stale = check("demo no-audio").unwrap();
        plan.save().unwrap();
        assert!(stale.save().is_err());
        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .ends_with("net none\nnovideo\ninclude /etc/firejail/demo.profile\n")
        );
        let undo = check("undo demo").unwrap();
        fs::write(&path, "keep").unwrap();
        assert!(undo.save().is_err());
        assert!(check("undo demo").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "keep");
        fs::write(&path, render("demo", 2)).unwrap();
        check("undo demo").unwrap().save().unwrap();
        assert!(!path.exists());
    }
    #[test]
    fn requires_a_base_and_fixed_restrictions() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("demo.profile"), "private-tmp").unwrap();
        for bad in [
            "missing no-video",
            "demo",
            "../demo no-video",
            "demo include",
            "demo net none",
            "demo no-audio;",
        ] {
            assert!(prepare(bad, dir, dir).is_err());
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir, dir.join("linuxcraft")).unwrap();
            assert!(prepare("demo no-audio", dir, dir).is_err());
        }
    }
}
