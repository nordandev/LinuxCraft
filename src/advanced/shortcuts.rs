// Made by Nordan
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

fn folder() -> Result<PathBuf, String> {
    let data = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".local/share"))
        })
        .ok_or("Cannot find the user application menu.")?;
    Ok(data.join("applications"))
}

fn broken(path: &Path) -> bool {
    path.is_symlink() && fs::metadata(path).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
}

fn check_dir(dir: &Path) -> Result<(), String> {
    if !fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) {
        return Err("The user application directory is missing or is a link.".into());
    }
    Ok(())
}

pub fn list() -> Result<String, String> {
    listing(&folder()?)
}

fn listing(dir: &Path) -> Result<String, String> {
    check_dir(dir)?;
    let mut names: Vec<_> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter(|f| broken(&f.path()))
        .filter_map(|f| f.file_name().into_string().ok())
        .filter(|s| s.ends_with(".desktop") && super::safe_text(s) && !s.contains(['\n', '\t']))
        .collect();
    names.sort();
    Ok(if names.is_empty() {
        "No broken menu links found.".into()
    } else {
        format!("Choose one broken menu link.\n{}", names.join("\n"))
    })
}

fn inspect(dir: &Path, name: &str) -> Result<(PathBuf, PathBuf, String), String> {
    check_dir(dir)?;
    if !name.ends_with(".desktop") || Path::new(name).file_name() != Some(name.as_ref()) {
        return Err("Use a single .desktop file name or enter list.".into());
    }
    let file = dir.join(name);
    let backup = dir.join(format!("{name}.linuxcraft-backup"));
    if !broken(&file)
        || !fs::symlink_metadata(&backup).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    {
        return Err("Expected a broken link with no previous backup.".into());
    }
    let target = fs::read_link(&file).map_err(|e| e.to_string())?;
    let message = format!(
        "Move {file:?} pointing to {target:?} out of the menu.\nRename {backup:?} to the original name to restore it."
    );
    Ok((file, backup, message))
}

pub fn preview(input: &str) -> Result<String, String> {
    Ok(inspect(&folder()?, input)?.2)
}
pub fn apply(input: &str) -> Result<(), String> {
    move_link(&folder()?, input)
}

fn move_link(dir: &Path, input: &str) -> Result<(), String> {
    let (path, backup, _) = inspect(dir, input)?;
    // Hard-link the symlink itself. An existing backup fails without replacement.
    fs::hard_link(&path, &backup).map_err(|e| e.to_string())?;
    if !broken(&path)
        || !backup.is_symlink()
        || fs::read_link(&path).ok() != fs::read_link(&backup).ok()
    {
        return Err(format!(
            "The link changed. Check both {path:?} and {backup:?}."
        ));
    }
    fs::remove_file(path).map_err(|e| e.to_string())
}

#[cfg(all(unix, test))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    #[test]
    fn only_a_dangling_menu_link_can_move() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        let path = dir.join("old.desktop");
        fs::write(dir.join("app"), "keep").unwrap();
        symlink("app", dir.join("live.desktop")).unwrap();
        symlink("gone", &path).unwrap();
        assert!(listing(dir).unwrap().ends_with("old.desktop"));
        for bad in ["app", "../old.desktop", "live.desktop", "./old.desktop"] {
            assert!(move_link(dir, bad).is_err());
        }
        move_link(dir, "old.desktop").unwrap();
        assert!(!path.is_symlink());
        assert_eq!(
            fs::read_link(dir.join("old.desktop.linuxcraft-backup")).unwrap(),
            Path::new("gone")
        );
        symlink("other", &path).unwrap();
        assert!(move_link(dir, "old.desktop").is_err());
        assert_eq!(fs::read_to_string(dir.join("app")).unwrap(), "keep");
    }
}
