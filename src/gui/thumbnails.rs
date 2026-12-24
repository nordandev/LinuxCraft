// Made by Nordan
use std::{
    env,
    ffi::{OsStr, OsString},
    fs::{self, File, Metadata},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

const FOLDERS: [&str; 4] = ["normal", "large", "x-large", "xx-large"];
const CHANGED: &str = "The thumbnail cache changed after the review. Review it again.";

type Identity = (u64, u64);

#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    id: Identity,
    size: u64,
    modified: (i64, i64),
}

#[derive(Debug, Clone)]
struct Folder {
    name: &'static str,
    id: Identity,
    files: Vec<(OsString, Stamp)>,
}
impl Folder {
    fn size(&self) -> u64 {
        self.files.iter().map(|(_, stamp)| stamp.size).sum()
    }
}

#[derive(Debug, Clone)]
pub(super) struct Review {
    root: PathBuf,
    id: Identity,
    folders: Vec<Folder>,
}

pub(super) fn review() -> Result<Review, String> {
    if !cfg!(target_os = "linux") {
        return Err("Requires Linux.".into());
    }
    let path = |key| {
        env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let cache = path("XDG_CACHE_HOME")
        .or_else(|| path("HOME").map(|p| p.join(".cache")))
        .ok_or("No user cache folder is available.")?;
    scan(&cache)
}

impl Review {
    fn count(&self) -> usize {
        self.folders.iter().map(|f| f.files.len()).sum()
    }

    fn size(&self) -> u64 {
        self.folders.iter().map(Folder::size).sum()
    }

    pub(super) fn describe(&self) -> String {
        if self.count() == 0 {
            return format!("No thumbnails found in {}.", self.root.display());
        }
        let mut text = format!(
            "Remove cached thumbnails for your user account.\n\nFiles: {}\nSize: {}\n",
            self.count(),
            human(self.size())
        );
        for folder in &self.folders {
            text += &format!(
                "\n{}\nFiles: {}, size: {}\n",
                self.root.join(folder.name).display(),
                folder.files.len(),
                human(folder.size())
            );
        }
        text + "\nApps recreate thumbnails when needed. Failure records, newer thumbnails and other files stay."
    }

    pub(super) fn apply(&self) -> Result<String, String> {
        let count = self.count();
        if count == 0 {
            return Ok("No thumbnails to remove.".into());
        }
        let root = reopen(&self.root, &self.root, self.id)?;
        let mut folders = Vec::new();
        // Check every target before removing the first one.
        for folder in &self.folders {
            let shown = self.root.join(folder.name);
            let dir = reopen(&pinned(&root).join(folder.name), &shown, folder.id)?;
            for (name, stamp) in &folder.files {
                unchanged(&pinned(&dir).join(name), stamp)?;
            }
            folders.push((dir, shown, folder));
        }
        let mut removed = 0;
        for (dir, shown, folder) in &folders {
            for (name, old) in &folder.files {
                let path = pinned(dir).join(name);
                unchanged(&path, old)
                    .and_then(|()| {
                        fs::remove_file(&path).map_err(|e| failed("remove", &shown.join(name), e))
                    })
                    .map_err(|e| {
                        format!("Stopped after removing {removed} of {count} files. {e}")
                    })?;
                removed += 1;
            }
        }
        Ok(format!(
            "Thumbnails removed: {removed} ({}).",
            human(self.size())
        ))
    }
}

fn scan(cache: &Path) -> Result<Review, String> {
    let cache = match fs::canonicalize(cache) {
        Ok(path) => path,
        Err(e) if e.kind() == ErrorKind::NotFound => cache.to_path_buf(),
        Err(e) => return Err(failed("open", cache, e)),
    };
    let mut review = Review {
        root: cache.join("thumbnails"),
        id: (0, 0),
        folders: Vec::new(),
    };
    let Some((root, id)) = open_dir(&review.root, &review.root)? else {
        return Ok(review);
    };
    review.id = id;
    for name in FOLDERS {
        let shown = review.root.join(name);
        let Some((dir, id)) = open_dir(&pinned(&root).join(name), &shown)? else {
            continue;
        };
        let files = list(&pinned(&dir)).map_err(|e| failed("read", &shown, e))?;
        if !files.is_empty() {
            review.folders.push(Folder { name, id, files });
        }
    }
    Ok(review)
}

fn list(dir: &Path) -> io::Result<Vec<(OsString, Stamp)>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let name = entry?.file_name();
        if !is_thumbnail(&name) {
            continue;
        }
        match fs::symlink_metadata(dir.join(&name)) {
            Ok(meta) if meta.is_file() => files.push((name, stamp(&meta))),
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(files)
}

// The FreeDesktop thumbnail specification names each file after the MD5 of its URI.
fn is_thumbnail(name: &OsStr) -> bool {
    name.to_str()
        .and_then(|name| name.strip_suffix(".png"))
        .is_some_and(|hash| {
            hash.len() == 32 && hash.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
        })
}

fn open_dir(path: &Path, shown: &Path) -> Result<Option<(File, Identity)>, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(failed("open", shown, e)),
    };
    if !meta.is_dir() {
        return Err(format!(
            "{} is a link or a file. Expected a real folder.",
            shown.display()
        ));
    }
    // The trailing dot makes the open fail on anything except a folder.
    let dir = File::open(path.join(".")).map_err(|e| failed("open", shown, e))?;
    let opened = dir.metadata().map_err(|e| failed("open", shown, e))?;
    let id = stamp(&meta).id;
    if stamp(&opened).id != id {
        return Err(CHANGED.into());
    }
    Ok(Some((dir, id)))
}

fn reopen(path: &Path, shown: &Path, expected: Identity) -> Result<File, String> {
    match open_dir(path, shown)? {
        Some((dir, id)) if id == expected => Ok(dir),
        _ => Err(CHANGED.into()),
    }
}

fn unchanged(path: &Path, old: &Stamp) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && stamp(&meta) == *old => Ok(()),
        _ => Err(CHANGED.into()),
    }
}

// Paths through an open folder keep pointing at it if its name is replaced by a link.
#[cfg(target_os = "linux")]
fn pinned(dir: &File) -> PathBuf {
    use std::os::fd::AsRawFd;
    format!("/proc/self/fd/{}", dir.as_raw_fd()).into()
}

#[cfg(target_os = "linux")]
fn stamp(meta: &Metadata) -> Stamp {
    use std::os::unix::fs::MetadataExt;
    Stamp {
        id: (meta.dev(), meta.ino()),
        size: meta.size(),
        modified: (meta.mtime(), meta.mtime_nsec()),
    }
}

#[cfg(not(target_os = "linux"))]
fn pinned(_: &File) -> PathBuf {
    unreachable!("review requires Linux")
}

#[cfg(not(target_os = "linux"))]
fn stamp(_: &Metadata) -> Stamp {
    unreachable!("review requires Linux")
}

fn failed(action: &str, path: &Path, error: io::Error) -> String {
    format!("Could not {action} {}. {error}", path.display())
}

fn human(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.1} KiB", bytes as f64 / 1024.0),
        1_048_576..1_073_741_824 => format!("{:.1} MiB", bytes as f64 / 1_048_576.0),
        _ => format!("{:.1} GiB", bytes as f64 / 1_073_741_824.0),
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn thumb(cache: &Path, folder: &str, digit: &str) -> PathBuf {
        let dir = cache.join("thumbnails").join(folder);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("{}.png", digit.repeat(32)));
        fs::write(&file, [0; 1024]).unwrap();
        file
    }

    #[test]
    fn removes_only_reviewed_thumbnails() {
        let temp = tempfile::tempdir().unwrap();
        let cache = temp.path();
        let reviewed = [thumb(cache, "normal", "a"), thumb(cache, "xx-large", "0")];
        let outside = cache.join("outside");
        fs::write(&outside, "keep").unwrap();
        let normal = cache.join("thumbnails/normal");
        let link = normal.join(format!("{}.png", "b".repeat(32)));
        symlink(&outside, &link).unwrap();
        let mut kept = vec![
            outside,
            link,
            thumb(cache, "fail/app", "c"),
            thumb(cache, "other", "d"),
            thumb(cache, "normal", "A"),
            normal.join("photo.png"),
        ];
        fs::write(&kept[5], "keep").unwrap();

        let review = scan(cache).unwrap();
        assert_eq!((review.count(), review.size()), (2, 2048));
        let text = review.describe();
        assert!(text.contains("Files: 2\nSize: 2.0 KiB"));
        for folder in ["normal", "xx-large"] {
            let path = review.root.join(folder);
            assert!(text.contains(&path.display().to_string()));
        }

        kept.push(thumb(cache, "normal", "e"));
        assert!(review.apply().unwrap().contains("removed: 2"));
        assert!(reviewed.iter().all(|p| !p.exists()));
        assert!(kept.iter().all(|p| p.exists()));
    }

    #[test]
    fn a_changed_file_stops_the_whole_cleanup() {
        let temp = tempfile::tempdir().unwrap();
        let first = thumb(temp.path(), "normal", "a");
        let last = thumb(temp.path(), "x-large", "b");
        let review = scan(temp.path()).unwrap();
        fs::write(&last, "new").unwrap();
        assert_eq!(review.apply().unwrap_err(), CHANGED);
        assert!(first.exists() && last.exists());

        let review = scan(temp.path()).unwrap();
        fs::remove_file(&last).unwrap();
        symlink(&first, &last).unwrap();
        assert_eq!(review.apply().unwrap_err(), CHANGED);
        assert!(first.exists());
    }

    #[test]
    fn refuses_linked_or_replaced_folders() {
        let temp = tempfile::tempdir().unwrap();
        let cache = temp.path().join("cache");
        let file = thumb(&cache, "large", "a");
        let review = scan(&cache).unwrap();

        let folder = cache.join("thumbnails/large");
        let moved = temp.path().join("moved");
        fs::rename(&folder, &moved).unwrap();
        symlink(&moved, &folder).unwrap();
        assert!(scan(&cache).is_err());
        assert!(review.apply().is_err());
        assert!(file.exists());

        fs::remove_file(&folder).unwrap();
        fs::create_dir(&folder).unwrap();
        assert_eq!(review.apply().unwrap_err(), CHANGED);
        assert!(moved.join(file.file_name().unwrap()).exists());

        let root = cache.join("thumbnails");
        fs::rename(&root, temp.path().join("root")).unwrap();
        symlink(temp.path().join("root"), &root).unwrap();
        assert!(scan(&cache).is_err());
    }

    #[test]
    fn a_missing_cache_is_empty() {
        let temp = tempfile::tempdir().unwrap();
        let review = scan(&temp.path().join("missing")).unwrap();
        assert!(review.describe().starts_with("No thumbnails found"));
        assert_eq!(review.apply().unwrap(), "No thumbnails to remove.");
        assert!(!temp.path().join("missing").exists());
    }
}
