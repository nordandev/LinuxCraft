// Made by Nordan
use std::collections::hash_map::DefaultHasher;
use std::ffi::OsString;
use std::fs::{self, File, Metadata};
use std::hash::{Hash, Hasher};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

const EMPTY: &str = "The home trash is empty.";
const SHOWN: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    name: OsString,
    dir: bool,
    size: u64,
    count: usize,
    // Covers the path, identity, mode, length and modification time of every nested file.
    stamp: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Review {
    root: PathBuf,
    folders: [(u64, u64); 3],
    files: Vec<Entry>,
    info: Vec<Entry>,
}

/// An empty or missing trash is an error, so there is never an empty review to confirm.
pub(super) fn review() -> Result<Review, String> {
    let app = super::settings::data_dir().map_err(|e| e.to_string())?;
    review_in(app.parent().ok_or("No user data folder is available.")?)
}

fn review_in(data: &Path) -> Result<Review, String> {
    let root = fs::canonicalize(data)
        .map(|path| path.join("Trash"))
        .and_then(|root| fs::symlink_metadata(&root).map(|_| root))
        .map_err(|e| match e.kind() {
            ErrorKind::NotFound => EMPTY.into(),
            _ => format!("Could not read the home trash. {e}"),
        })?;
    let (review, ..) = load(&root)?;
    if review.files.is_empty() && review.info.is_empty() {
        return Err(EMPTY.into());
    }
    Ok(review)
}

impl Review {
    pub(super) fn describe(&self) -> String {
        let files = self.root.join("files");
        let mut text = format!(
            "Permanently delete everything in the home trash? LinuxCraft cannot restore it.\n\nItems      {}\nContents   {} files and folders\nFile size  {}\nRecords    {} .trashinfo files\nItems in   {files:?}\nRecords in {:?}\n\nThis covers only your home trash. Trash folders on other drives stay unchanged.",
            self.files.len(),
            self.files.iter().map(|e| e.count).sum::<usize>(),
            size(self.files.iter().map(|e| e.size).sum()),
            self.info.len(),
            self.root.join("info"),
        );
        if !self.files.is_empty() {
            text.push_str("\n\nItems to delete:");
        }
        // Debug formatting escapes control characters in file names.
        for entry in self.files.iter().take(SHOWN) {
            text.push_str(&format!("\n{:?}", files.join(&entry.name)));
        }
        if self.files.len() > SHOWN {
            text.push_str(&format!("\nand {} more", self.files.len() - SHOWN));
        }
        text
    }

    pub(super) fn apply(&self) -> Result<String, String> {
        // The open folders keep later path swaps from redirecting the deletion.
        let (current, files, info) = load(&self.root)?;
        if current != *self {
            return Err(
                "The home trash changed after the review. Nothing was deleted. Review it again."
                    .into(),
            );
        }
        let (files_dir, info_dir) = (via(&files), via(&info));
        let (mut deleted, mut bytes, mut failed) = (0, 0, Vec::new());
        for entry in &self.files {
            match delete(&files_dir, entry) {
                Ok(()) => {
                    deleted += 1;
                    bytes += entry.size;
                }
                Err(e) => failed.push(format!(
                    "{:?}: {e}",
                    self.root.join("files").join(&entry.name)
                )),
            }
        }
        for entry in &self.info {
            // Keep the record while its item exists, so the item can still be restored.
            let item = files_dir.join(Path::new(&entry.name).with_extension(""));
            if fs::symlink_metadata(item).is_err_and(|e| e.kind() == ErrorKind::NotFound)
                && let Err(e) = delete(&info_dir, entry)
            {
                failed.push(format!(
                    "{:?}: {e}",
                    self.root.join("info").join(&entry.name)
                ));
            }
        }
        let summary = format!(
            "Permanently deleted {deleted} of {} items ({}) from the home trash.",
            self.files.len(),
            size(bytes)
        );
        match failed.first() {
            None => Ok(summary),
            Some(first) => Err(format!(
                "{summary} Errors: {}. Some contents of a failed folder may already be deleted. First error: {first}",
                failed.len()
            )),
        }
    }
}

fn load(root: &Path) -> Result<(Review, File, File), String> {
    let (trash, trash_id) = open(root, root)?;
    let (files_path, info_path) = (root.join("files"), root.join("info"));
    let (files, files_id) = open(&via(&trash).join("files"), &files_path)?;
    let (info, info_id) = open(&via(&trash).join("info"), &info_path)?;
    let mounts = fs::read("/proc/self/mountinfo")
        .map_err(|e| format!("Could not check mounted filesystems. {e}"))?;
    if mounted(root, &String::from_utf8_lossy(&mounts)) {
        return Err(format!(
            "A filesystem is mounted inside {root:?}. Unmount it and review the trash again."
        ));
    }
    let review = Review {
        root: root.to_owned(),
        folders: [trash_id, files_id, info_id],
        files: list(&via(&files), &files_path, false)?,
        info: list(&via(&info), &info_path, true)?,
    };
    Ok((review, files, info))
}

fn open(path: &Path, shown: &Path) -> Result<(File, (u64, u64)), String> {
    let check = || -> io::Result<_> {
        let meta = fs::symlink_metadata(path)?;
        if !meta.is_dir() {
            return Err(io::Error::other(
                "It is a symbolic link or a file, not a folder.",
            ));
        }
        let file = File::open(path)?;
        let (dev, ino, uid, ..) = stat(&meta);
        let opened = stat(&file.metadata()?);
        if (opened.0, opened.1) != (dev, ino) {
            return Err(io::Error::other("It changed during the check."));
        }
        if uid != stat(&fs::metadata("/proc/self")?).2 {
            return Err(io::Error::other("It belongs to another user."));
        }
        Ok((file, (dev, ino)))
    };
    check().map_err(|e| format!("Could not open {shown:?}. {e}"))
}

fn list(dir: &Path, shown: &Path, records: bool) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    for item in fs::read_dir(dir).map_err(|e| format!("Could not read {shown:?}. {e}"))? {
        let item = item.map_err(|e| format!("Could not read {shown:?}. {e}"))?;
        let name = item.file_name();
        let fail = |e: io::Error| format!("Could not read {:?}. {e}", shown.join(&name));
        if records
            && (Path::new(&name).extension() != Some("trashinfo".as_ref())
                || !item.file_type().map_err(fail)?.is_file())
        {
            continue;
        }
        entries.push(scan(&item.path()).map_err(fail)?);
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

fn scan(path: &Path) -> io::Result<Entry> {
    let mut entry = Entry {
        name: path.file_name().unwrap_or_default().to_owned(),
        dir: fs::symlink_metadata(path)?.is_dir(),
        size: 0,
        count: 0,
        stamp: 0,
    };
    let mut hasher = DefaultHasher::new();
    let mut pending = vec![path.to_owned()];
    while let Some(next) = pending.pop() {
        let meta = fs::symlink_metadata(&next)?;
        next.strip_prefix(path).ok().hash(&mut hasher);
        (stat(&meta), meta.len()).hash(&mut hasher);
        entry.count += 1;
        if meta.is_dir() {
            let mut children = fs::read_dir(&next)?
                .map(|child| child.map(|c| c.path()))
                .collect::<io::Result<Vec<_>>>()?;
            children.sort();
            pending.extend(children);
        } else if meta.is_file() {
            entry.size = entry.size.saturating_add(meta.len());
        }
    }
    entry.stamp = hasher.finish();
    Ok(entry)
}

fn delete(dir: &Path, entry: &Entry) -> io::Result<()> {
    let path = dir.join(&entry.name);
    if scan(&path)? != *entry {
        return Err(io::Error::other("It changed after the review."));
    }
    // Neither call follows symbolic links.
    if entry.dir {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// Finds mounts below `root`, including bind mounts that share its device number.
fn mounted(root: &Path, table: &str) -> bool {
    let root = root
        .to_string_lossy()
        .replace('\\', "\\134")
        .replace(' ', "\\040")
        .replace('\t', "\\011")
        .replace('\n', "\\012");
    table
        .lines()
        .filter_map(|line| line.split(' ').nth(4))
        .filter_map(|mount| Path::new(mount).strip_prefix(&root).ok())
        .any(|rest| !rest.as_os_str().is_empty())
}

fn size(bytes: u64) -> String {
    let (mut value, mut unit) = (bytes as f64, "bytes");
    for next in ["KiB", "MiB", "GiB", "TiB"] {
        if value < 1024. {
            break;
        }
        (value, unit) = (value / 1024., next);
    }
    if unit == "bytes" {
        format!("{bytes} bytes")
    } else {
        format!("{value:.1} {unit}")
    }
}

type Stat = (u64, u64, u32, u32, i64, i64);

#[cfg(target_os = "linux")]
fn stat(meta: &Metadata) -> Stat {
    use std::os::unix::fs::MetadataExt;
    (
        meta.dev(),
        meta.ino(),
        meta.uid(),
        meta.mode(),
        meta.mtime(),
        meta.mtime_nsec(),
    )
}

/// Returns a path that stays bound to the open folder after a rename.
#[cfg(target_os = "linux")]
fn via(dir: &File) -> PathBuf {
    use std::os::fd::AsRawFd;
    format!("/proc/self/fd/{}", dir.as_raw_fd()).into()
}

// main refuses other systems before the window opens.
#[cfg(not(target_os = "linux"))]
fn stat(_: &Metadata) -> Stat {
    unreachable!("LinuxCraft requires Linux.")
}

#[cfg(not(target_os = "linux"))]
fn via(_: &File) -> PathBuf {
    unreachable!("LinuxCraft requires Linux.")
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::TempDir;

    fn sample() -> (TempDir, PathBuf) {
        let data = tempfile::tempdir().unwrap();
        let trash = data.path().join("Trash");
        fs::create_dir_all(trash.join("files/folder")).unwrap();
        fs::create_dir(trash.join("info")).unwrap();
        fs::write(trash.join("files/note.txt"), b"12345").unwrap();
        fs::write(trash.join("files/folder/nested"), b"123").unwrap();
        for name in ["note.txt", "folder", "orphan"] {
            let record = trash.join(format!("info/{name}.trashinfo"));
            fs::write(record, b"[Trash Info]\n").unwrap();
        }
        (data, trash)
    }

    #[test]
    fn empties_only_reviewed_trash() {
        let (data, trash) = sample();
        let outside = data.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("keep"), b"keep").unwrap();
        symlink(&outside, trash.join("files/link")).unwrap();
        symlink(&outside, trash.join("files/folder/link")).unwrap();
        symlink(outside.join("keep"), trash.join("info/link.trashinfo")).unwrap();
        fs::write(trash.join("info/unrelated"), b"keep").unwrap();
        fs::write(trash.join("directorysizes"), b"keep").unwrap();

        let review = review_in(data.path()).unwrap();
        let text = review.describe();
        assert!(text.contains("Items      3\nContents   5 files and folders\nFile size  8 bytes"));
        assert!(text.contains("Records    3 "));
        assert!(text.contains("files/note.txt"));
        assert!(text.contains("Permanently delete"));
        assert!(review.apply().unwrap().contains("3 of 3 items (8 bytes)"));

        assert_eq!(fs::read_dir(trash.join("files")).unwrap().count(), 0);
        assert_eq!(fs::read_dir(trash.join("info")).unwrap().count(), 2);
        assert!(trash.join("directorysizes").exists());
        assert_eq!(fs::read(outside.join("keep")).unwrap(), b"keep");
        assert!(review.apply().is_err());
    }

    #[test]
    fn refuses_changed_contents_without_deleting() {
        for changed in ["folder/nested", "new"] {
            let (data, trash) = sample();
            let review = review_in(data.path()).unwrap();
            fs::write(trash.join("files").join(changed), b"changed").unwrap();
            assert!(review.apply().unwrap_err().contains("Nothing was deleted"));
            assert!(trash.join("files/note.txt").exists());
            assert!(trash.join("files").join(changed).exists());
            assert!(trash.join("info/orphan.trashinfo").exists());
        }
        let (_data, trash) = sample();
        let entry = scan(&trash.join("files/folder")).unwrap();
        fs::write(trash.join("files/folder/nested"), b"changed").unwrap();
        assert!(delete(&trash.join("files"), &entry).is_err());
        assert!(trash.join("files/folder/nested").exists());
    }

    #[test]
    fn refuses_linked_or_replaced_folders() {
        for name in ["Trash", "Trash/files", "Trash/info"] {
            let (data, _) = sample();
            let review = review_in(data.path()).unwrap();
            let (path, moved) = (data.path().join(name), data.path().join("moved"));
            fs::rename(&path, &moved).unwrap();
            symlink(&moved, &path).unwrap();
            assert!(review_in(data.path()).is_err());
            assert!(review.apply().is_err());
            assert!(fs::read_dir(&moved).unwrap().count() > 0);
        }
        let (data, trash) = sample();
        let review = review_in(data.path()).unwrap();
        fs::rename(trash.join("files"), data.path().join("moved")).unwrap();
        fs::create_dir(trash.join("files")).unwrap();
        assert!(review.apply().is_err());
        assert!(data.path().join("moved/note.txt").exists());
    }

    #[test]
    fn reports_missing_and_empty_trash() {
        let data = tempfile::tempdir().unwrap();
        assert_eq!(review_in(data.path()).unwrap_err(), EMPTY);
        assert_eq!(review_in(&data.path().join("none")).unwrap_err(), EMPTY);
        fs::create_dir_all(data.path().join("Trash/files")).unwrap();
        fs::create_dir(data.path().join("Trash/info")).unwrap();
        assert_eq!(review_in(data.path()).unwrap_err(), EMPTY);
    }

    #[test]
    fn escapes_names_and_finds_nested_mounts() {
        let (data, trash) = sample();
        fs::write(trash.join("files/a\nb"), b"").unwrap();
        assert!(
            review_in(data.path())
                .unwrap()
                .describe()
                .contains("a\\nb\"")
        );
        let root = Path::new("/home/a b/Trash");
        let line = |path| format!("36 35 98:0 / {path} rw - ext4 /dev/sda1 rw\n");
        assert!(mounted(root, &line("/home/a\\040b/Trash/files/disk")));
        assert!(!mounted(root, &line("/home/a\\040b/Trash")));
        assert!(!mounted(root, &line("/home/a\\040b/Trash2/files")));
        assert_eq!(size(1536), "1.5 KiB");
    }
}
