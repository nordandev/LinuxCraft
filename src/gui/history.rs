// Made by Nordan
use super::settings::now;
use std::{
    env,
    ffi::OsString,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const FILE: &str = "history.log";
const MAX_BYTES: usize = 16 * 1024;
const MAX_IDS: usize = 20;
const MAX_ID_LEN: usize = 64;
const OUTCOMES: [&str; 4] = ["ok", "failed", "cancelled", "terminal"];

// Pass catalog IDs only. The character check rejects commands and paths but cannot prove membership.
pub(super) fn record(ids: &[&str], outcome: &str) -> Result<(), String> {
    append(&dir()?, ids, outcome, now())
}

pub(super) fn read() -> Result<String, String> {
    show(&dir()?)
}

pub(super) fn clear() -> Result<String, String> {
    remove(&dir()?)
}

pub(super) fn dir() -> Result<PathBuf, String> {
    state_dir(env::var_os("XDG_STATE_HOME"), env::var_os("HOME"))
}

fn state_dir(state: Option<OsString>, home: Option<OsString>) -> Result<PathBuf, String> {
    let absolute = |value: Option<OsString>| value.map(PathBuf::from).filter(|p| p.is_absolute());
    absolute(state)
        .or_else(|| absolute(home).map(|p| p.join(".local/state")))
        .map(|p| p.join("linuxcraft"))
        .ok_or_else(|| "No user folder is available.".into())
}

fn append(dir: &Path, ids: &[&str], outcome: &str, time: u64) -> Result<(), String> {
    if !OUTCOMES.contains(&outcome) {
        return Err("Unknown history outcome.".into());
    }
    if ids.is_empty() || !ids.iter().all(|id| valid_id(id)) {
        return Err("History accepts catalog IDs only.".into());
    }
    let mut text = format!(
        "{}  {outcome:<9}  {}",
        stamp(time),
        ids[..ids.len().min(MAX_IDS)].join(", ")
    );
    if ids.len() > MAX_IDS {
        text.push_str(&format!(" and {} more", ids.len() - MAX_IDS));
    }
    text.push('\n');
    text.push_str(&load(dir).map_err(|e| format!("Cannot read history. {e}"))?);
    // Entries are newest first, so whole lines are dropped from the end.
    if text.len() > MAX_BYTES {
        let end = text.as_bytes()[..MAX_BYTES]
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(0, |i| i + 1);
        text.truncate(end);
    }
    store(dir, &text).map_err(|e| format!("Cannot save history. {e}"))
}

fn show(dir: &Path) -> Result<String, String> {
    let text = load(dir).map_err(|e| format!("Cannot read history. {e}"))?;
    Ok(match text.trim_end() {
        "" => "No actions recorded.".into(),
        entries => entries.into(),
    })
}

fn remove(dir: &Path) -> Result<String, String> {
    match safe_path(dir).and_then(fs::remove_file) {
        Ok(()) => Ok("History cleared.".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok("History is already empty.".into()),
        Err(e) => Err(format!("Cannot clear history. {e}")),
    }
}

fn valid_id(id: &str) -> bool {
    id.len() <= MAX_ID_LEN
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

// Reject links and special files in the app folder. A missing folder or file is fine.
fn safe_path(dir: &Path) -> io::Result<PathBuf> {
    let file = dir.join(FILE);
    for (path, folder) in [(dir, true), (file.as_path(), false)] {
        match fs::symlink_metadata(path) {
            Ok(meta) if folder && meta.is_dir() || !folder && meta.is_file() => (),
            Ok(_) => {
                return Err(io::Error::other(
                    "Expected a regular history file and folder.",
                ));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
    }
    Ok(file)
}

fn load(dir: &Path) -> io::Result<String> {
    let file = match fs::File::open(safe_path(dir)?) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(e),
    };
    let mut data = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut data)?;
    if data.len() > MAX_BYTES {
        return Err(io::Error::other(
            "The file exceeds the size limit. Clear history to start again.",
        ));
    }
    String::from_utf8(data)
        .map_err(|_| io::Error::other("The file is damaged. Clear history to start again."))
}

fn store(dir: &Path, text: &str) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)?;
    // The temporary file is private to the user. Renaming it replaces a link without following it.
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(text.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(safe_path(dir)?)?;
    Ok(())
}

// Convert Unix time to a Gregorian date with years that start in March.
pub(super) fn stamp(time: u64) -> String {
    let days = time / 86400 + 719468;
    let (era, day) = (days / 146097, days % 146097);
    let year = (day - day / 1460 + day / 36524 - day / 146096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let shifted = (5 * day + 2) / 153;
    let date = day - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{date:02} {:02}:{:02} UTC",
        time / 3600 % 24,
        time / 60 % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc_dates() {
        for (time, text) in [
            (0, "1970-01-01 00:00 UTC"),
            (951782400, "2000-02-29 00:00 UTC"),
            (1798124645, "2026-12-24 15:04 UTC"),
        ] {
            assert_eq!(stamp(time), text);
        }
    }

    #[test]
    fn prefers_an_absolute_state_folder() {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().join("state");
        let home = root.path().join("home");
        assert_eq!(
            state_dir(Some(state.clone().into()), Some(home.clone().into())).unwrap(),
            state.join("linuxcraft")
        );
        for value in [None, Some("".into()), Some("relative".into())] {
            assert_eq!(
                state_dir(value, Some(home.clone().into())).unwrap(),
                home.join(".local/state").join("linuxcraft")
            );
        }
        assert!(state_dir(None, Some("relative".into())).is_err());
        assert!(state_dir(None, None).is_err());
    }

    #[test]
    fn records_newest_first_and_clears() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("state/linuxcraft");
        assert_eq!(show(&dir).unwrap(), "No actions recorded.");
        assert!(!dir.exists());
        append(&dir, &["firefox", "lm_sensors"], "terminal", 0).unwrap();
        append(&dir, &["org.gimp.GIMP"], "ok", 86400).unwrap();
        assert_eq!(
            show(&dir).unwrap(),
            "1970-01-02 00:00 UTC  ok         org.gimp.GIMP\n1970-01-01 00:00 UTC  terminal   firefox, lm_sensors"
        );
        assert_eq!(remove(&dir).unwrap(), "History cleared.");
        assert_eq!(remove(&dir).unwrap(), "History is already empty.");
        assert_eq!(show(&dir).unwrap(), "No actions recorded.");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    }

    #[test]
    fn rejects_other_text_without_writing_or_repeating_it() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("linuxcraft");
        let long = "a".repeat(MAX_ID_LEN + 1);
        for id in [
            "",
            "--help",
            "sudo pacman",
            "/home/name",
            "git;id",
            "git\nok",
            "é",
            &long,
        ] {
            let error = append(&dir, &["git", id], "ok", 0).unwrap_err();
            assert_eq!(error, "History accepts catalog IDs only.");
        }
        assert!(append(&dir, &[], "ok", 0).is_err());
        assert!(append(&dir, &["git"], "exit 1", 0).is_err());
        assert!(!dir.exists());
    }

    #[test]
    fn drops_the_oldest_entries_at_the_size_limit() {
        let root = tempfile::tempdir().unwrap();
        let id = "a".repeat(MAX_ID_LEN);
        let ids = vec![id.as_str(); MAX_IDS + 5];
        for day in 0..20 {
            append(root.path(), &ids, "cancelled", day * 86400).unwrap();
        }
        let text = fs::read_to_string(root.path().join(FILE)).unwrap();
        assert!(text.len() <= MAX_BYTES);
        assert!(text.starts_with("1970-01-20"));
        assert!(!text.contains("1970-01-01"));
        assert!(text.lines().count() > 1);
        assert!(text.lines().all(|line| line.ends_with(" and 5 more")));
    }

    #[test]
    fn keeps_unreadable_files_until_cleared() {
        for data in [vec![b'a'; MAX_BYTES + 1], vec![0xff]] {
            let root = tempfile::tempdir().unwrap();
            let file = root.path().join(FILE);
            fs::write(&file, &data).unwrap();
            assert!(show(root.path()).is_err());
            assert!(append(root.path(), &["git"], "ok", 0).is_err());
            assert_eq!(fs::read(&file).unwrap(), data);
            remove(root.path()).unwrap();
            append(root.path(), &["git"], "ok", 0).unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn refuses_links_and_keeps_history_private() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("linuxcraft");
        append(&dir, &["git"], "ok", 0).unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join(FILE)), 0o600);

        let linked = root.path().join("linked");
        symlink(&dir, &linked).unwrap();
        let other = root.path().join("other");
        fs::write(&other, "keep").unwrap();
        let folder = root.path().join("folder");
        fs::create_dir(&folder).unwrap();
        symlink(&other, folder.join(FILE)).unwrap();
        for path in [&linked, &folder] {
            assert!(append(path, &["git"], "ok", 0).is_err());
            assert!(show(path).is_err());
            assert!(remove(path).is_err());
        }
        assert_eq!(fs::read_to_string(&other).unwrap(), "keep");
        assert!(show(&dir).unwrap().ends_with("git"));
    }
}
