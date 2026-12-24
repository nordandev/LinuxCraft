// Made by Nordan
use super::{Id, Item, Page, settings::config_path};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const VERSION: u8 = 1;
const MAX_BYTES: u64 = 64 * 1024;
const MAX_NAME: usize = 64;
const EMPTY: &str = "No saved profiles.";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Setting {
    id: String,
    enabled: bool,
}

// A manifest holds catalog IDs and values only. The live catalog supplies every command.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u8,
    desktop: Option<String>,
    apps: Vec<String>,
    settings: Vec<Setting>,
}

pub(super) fn save(name: &str, items: &[Item], selected: &[&str]) -> Result<String, String> {
    save_in(&dir()?, name, items, selected)
}

pub(super) fn list() -> Result<String, String> {
    list_in(&dir()?).map_err(|e| format!("Cannot list profiles. {e}"))
}

// Returns missing apps, then settings whose live value differs. An empty list means no changes.
pub(super) fn load(name: &str, items: &[Item]) -> Result<Vec<Id>, String> {
    load_in(&dir()?, name, items)
}

fn dir() -> Result<PathBuf, String> {
    config_path()
        .map(|path| path.with_file_name("profiles"))
        .map_err(|e| e.to_string())
}

fn valid_name(name: &str) -> bool {
    let edge = |c: char| c.is_ascii_alphanumeric();
    name.len() <= MAX_NAME
        && name.starts_with(edge)
        && name.ends_with(edge)
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'-' | b'_'))
}

fn file_path(dir: &Path, name: &str) -> Result<PathBuf, String> {
    if !valid_name(name) {
        return Err(format!(
            "Use up to {MAX_NAME} English letters, digits, spaces, hyphens or underscores. Start and end the name with a letter or digit."
        ));
    }
    Ok(dir.join(format!("{name}.json")))
}

fn switches(items: &[Item]) -> impl Iterator<Item = (&Item, bool)> {
    items
        .iter()
        .filter_map(|item| Some((item, item.switch_state()?)))
}

// Some setting IDs exist on more than one desktop, so a profile records its own.
fn desktop(items: &[Item]) -> Option<Id> {
    switches(items).find_map(|(item, _)| match item.step.program {
        "kwriteconfig6" => Some("plasma"),
        "xfconf-query" => Some("xfce"),
        "hyprctl" => Some("hyprland"),
        "gsettings" => Some("gnome"),
        _ => None,
    })
}

// Reject links and special files. A missing path is fine.
fn exists(path: &Path, folder: bool) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if folder && meta.is_dir() || !folder && meta.is_file() => Ok(true),
        Ok(_) => Err(io::Error::other(
            "Expected a regular profile file and folder.",
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn save_in(dir: &Path, name: &str, items: &[Item], selected: &[&str]) -> Result<String, String> {
    let path = file_path(dir, name)?;
    let mut seen = HashSet::new();
    for id in selected {
        if !items.iter().any(|i| i.page == Page::Apps && i.id == *id) {
            return Err("Profiles accept apps from the catalog only.".into());
        }
        if !seen.insert(id) {
            return Err("The selection lists an app more than once.".into());
        }
    }
    let settings: Vec<_> = switches(items)
        .map(|(item, enabled)| Setting {
            id: item.id.into(),
            enabled,
        })
        .collect();
    if selected.is_empty() && settings.is_empty() {
        return Err("Select an app first. No desktop settings are available to save.".into());
    }
    let saved = format!(
        "Profile \"{name}\" saved. Apps: {}. Desktop settings: {}.",
        selected.len(),
        settings.len()
    );
    let profile = Profile {
        version: VERSION,
        desktop: desktop(items).map(Into::into),
        apps: selected.iter().map(|id| id.to_string()).collect(),
        settings,
    };
    match store(dir, &path, &profile) {
        Ok(()) => Ok(saved),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(format!(
            "Profile \"{name}\" already exists. Choose another name."
        )),
        Err(e) => Err(format!("Cannot save the profile. {e}")),
    }
}

fn store(dir: &Path, path: &Path, profile: &Profile) -> io::Result<()> {
    if !exists(dir, true)? {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(dir)?;
    }
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(&serde_json::to_vec_pretty(profile)?)?;
    file.as_file().sync_all()?;
    // This fails if the name is taken, even by a file created since the review.
    file.persist_noclobber(path)?;
    Ok(())
}

fn list_in(dir: &Path) -> io::Result<String> {
    if !exists(dir, true)? {
        return Ok(EMPTY.into());
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file()
            && let Some(name) = entry
                .file_name()
                .to_str()
                .and_then(|file| file.strip_suffix(".json"))
            && valid_name(name)
        {
            names.push(name.to_owned());
        }
    }
    if names.is_empty() {
        return Ok(EMPTY.into());
    }
    names.sort();
    Ok(names.join("\n"))
}

fn read(dir: &Path, path: &Path) -> io::Result<Option<Vec<u8>>> {
    if !exists(dir, true)? || !exists(path, false)? {
        return Ok(None);
    }
    let mut data = Vec::new();
    fs::File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("The file exceeds the size limit."));
    }
    Ok(Some(data))
}

fn load_in(dir: &Path, name: &str, items: &[Item]) -> Result<Vec<Id>, String> {
    let data = read(dir, &file_path(dir, name)?)
        .map_err(|e| format!("Cannot read the profile. {e}"))?
        .ok_or_else(|| format!("Profile \"{name}\" does not exist."))?;
    let profile: Profile = serde_json::from_slice(&data)
        .map_err(|_| format!("Profile \"{name}\" is damaged or has unsupported fields."))?;
    if profile.version != VERSION {
        return Err(format!(
            "Profile \"{name}\" uses an unsupported format version."
        ));
    }
    if !profile.settings.is_empty() && profile.desktop.as_deref() != desktop(items) {
        return Err(format!(
            "Profile \"{name}\" has settings for another desktop."
        ));
    }
    let mut seen = HashSet::new();
    let mut unique = |id: &str| {
        if seen.insert(id.to_owned()) {
            Ok(())
        } else {
            Err(format!("The profile lists {id:?} more than once."))
        }
    };
    let mut ids = Vec::new();
    for id in &profile.apps {
        unique(id)?;
        let item = items
            .iter()
            .find(|i| i.page == Page::Apps && i.id == id)
            .ok_or_else(|| format!("App {id:?} is unknown or unavailable on this system."))?;
        if !item.installed {
            ids.push(item.id);
        }
    }
    for setting in &profile.settings {
        let id = &setting.id;
        unique(id)?;
        let (item, enabled) = switches(items)
            .find(|(i, _)| i.id == id)
            .ok_or_else(|| format!("Setting {id:?} is unknown or unavailable on this system."))?;
        if setting.enabled != enabled {
            ids.push(item.id);
        }
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Mode, Step};

    fn item(id: Id, page: Page, program: Id, value: Id) -> Item {
        Item {
            id,
            page,
            group: "Test",
            title: id,
            detail: String::new(),
            installed: false,
            step: Step {
                mode: if page == Page::Tweaks {
                    Mode::Tweak
                } else {
                    Mode::Interactive
                },
                program,
                args: vec!["set", value],
            },
        }
    }

    // Animations are on and blur is off because each step holds the next value.
    fn items() -> Vec<Item> {
        vec![
            item("firefox", Page::Apps, "sudo", "firefox"),
            item("org.gimp.GIMP", Page::Apps, "flatpak", "org.gimp.GIMP"),
            item("upgrade", Page::Updates, "sudo", "-Syu"),
            item("animations", Page::Tweaks, "hyprctl", "false"),
            item("blur", Page::Tweaks, "hyprctl", "true"),
            item("border-1", Page::Tweaks, "hyprctl", "1"),
        ]
    }

    #[test]
    fn saves_ids_and_loads_only_differences() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("linuxcraft/profiles");
        let mut items = items();
        assert_eq!(
            save_in(&dir, "Work PC", &items, &["firefox", "org.gimp.GIMP"]).unwrap(),
            "Profile \"Work PC\" saved. Apps: 2. Desktop settings: 2."
        );
        let data: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join("Work PC.json")).unwrap()).unwrap();
        assert_eq!(
            data,
            serde_json::json!({
                "version": 1,
                "desktop": "hyprland",
                "apps": ["firefox", "org.gimp.GIMP"],
                "settings": [
                    {"id": "animations", "enabled": true},
                    {"id": "blur", "enabled": false}
                ]
            })
        );
        assert_eq!(
            load_in(&dir, "Work PC", &items).unwrap(),
            ["firefox", "org.gimp.GIMP"]
        );
        items[0].installed = true;
        items[3].step.args = vec!["set", "true"];
        assert_eq!(
            load_in(&dir, "Work PC", &items).unwrap(),
            ["org.gimp.GIMP", "animations"]
        );
        items[1].installed = true;
        items[3].step.args = vec!["set", "false"];
        assert!(load_in(&dir, "Work PC", &items).unwrap().is_empty());
    }

    #[test]
    fn rejects_unsafe_names_and_selections_without_writing() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("profiles");
        let long = "a".repeat(MAX_NAME + 1);
        for name in [
            "", ".", "..", "../a", "a/b", "a\\b", "/tmp/a", "a.json", " a", "a ", "-a", "a\nb",
            "a\0b", "é", &long,
        ] {
            assert!(save_in(&dir, name, &items(), &["firefox"]).is_err());
            assert!(load_in(&dir, name, &items()).is_err());
        }
        for ids in [
            &["firefox", "firefox"][..],
            &["upgrade"],
            &["blur"],
            &["--help"],
            &["firefox; id"],
        ] {
            assert!(save_in(&dir, "a", &items(), ids).is_err());
        }
        assert!(save_in(&dir, "a", &[], &[]).is_err());
        assert!(!dir.exists());
    }

    #[test]
    fn keeps_existing_profiles_and_lists_names() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("profiles");
        assert_eq!(list_in(&dir).unwrap(), EMPTY);
        assert!(!dir.exists());
        save_in(&dir, "b", &items(), &["firefox"]).unwrap();
        save_in(&dir, "a", &items(), &[]).unwrap();
        let before = fs::read(dir.join("b.json")).unwrap();
        assert_eq!(
            save_in(&dir, "b", &items(), &[]).unwrap_err(),
            "Profile \"b\" already exists. Choose another name."
        );
        assert_eq!(fs::read(dir.join("b.json")).unwrap(), before);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        fs::write(dir.join("notes.txt"), "").unwrap();
        fs::write(dir.join(".hidden.json"), "").unwrap();
        fs::create_dir(dir.join("folder.json")).unwrap();
        assert_eq!(list_in(&dir).unwrap(), "a\nb");
    }

    #[test]
    fn rejects_invalid_profiles() {
        let root = tempfile::tempdir().unwrap();
        let blur = r#"{"id":"blur","enabled":true}"#;
        let profile = |version: u8, desktop: &str, apps: &str, settings: &str| {
            format!(
                r#"{{"version":{version},"desktop":{desktop},"apps":[{apps}],"settings":[{settings}]}}"#
            )
        };
        let load = |data: &str| {
            fs::write(root.path().join("a.json"), data).unwrap();
            load_in(root.path(), "a", &items())
        };
        let hyprland = r#""hyprland""#;
        let valid = profile(1, hyprland, r#""firefox""#, blur);
        assert_eq!(load(&valid).unwrap(), ["firefox", "blur"]);
        // Apps load anywhere when a profile has no desktop settings.
        assert_eq!(
            load(&profile(1, "null", r#""firefox""#, "")).unwrap(),
            ["firefox"]
        );
        for data in [
            String::new(),
            "{invalid".into(),
            format!("{valid} {valid}"),
            valid.replacen('{', r#"{"command":"id","#, 1),
            valid.replacen('{', r#"{"version":1,"#, 1),
            valid.replace(r#""enabled":true"#, r#""enabled":"true""#),
            valid.replace(r#""enabled":true"#, r#""enabled":true,"args":[]"#),
            profile(2, hyprland, "", blur),
            profile(1, r#""gnome""#, "", blur),
            profile(1, "null", "", blur),
            profile(1, hyprland, r#""firefox","firefox""#, ""),
            profile(1, hyprland, r#""firefox; id""#, ""),
            profile(1, hyprland, r#""upgrade""#, ""),
            profile(1, hyprland, r#""blur""#, ""),
            profile(1, hyprland, "", &format!("{blur},{blur}")),
            profile(1, hyprland, "", &blur.replace("blur", "firefox")),
            profile(1, hyprland, "", &blur.replace("blur", "border-1")),
            profile(1, hyprland, "", &blur.replace("blur", "unknown")),
            format!("{valid}{}", " ".repeat(MAX_BYTES as usize)),
        ] {
            assert!(load(&data).is_err(), "{:.200}", data);
        }
        assert!(load_in(root.path(), "missing", &items()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_links_and_keeps_profiles_private() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("profiles");
        save_in(&dir, "a", &items(), &["firefox"]).unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join("a.json")), 0o600);

        symlink(dir.join("a.json"), dir.join("b.json")).unwrap();
        assert!(load_in(&dir, "b", &items()).is_err());
        assert!(save_in(&dir, "b", &items(), &[]).is_err());
        assert_eq!(list_in(&dir).unwrap(), "a");

        let linked = root.path().join("linked");
        symlink(&dir, &linked).unwrap();
        assert!(load_in(&linked, "a", &items()).is_err());
        assert!(save_in(&linked, "c", &items(), &[]).is_err());
        assert!(list_in(&linked).is_err());
        assert_eq!(load_in(&dir, "a", &items()).unwrap(), ["firefox"]);
    }
}
