// Made by Nordan
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const SYNTAX: &str = "Enter one line: preset SOURCE/PROFILE or undo SOURCE/PROFILE.";
const LIMITS: &str = "HTTP sites show a warning first. Saved passwords wait until you select the login field. Embedded content from other sites cannot open login prompts. Search suggestions and scripts in PDF files stop. Some video calls may fail on complex networks. Tracking protection stays as set in Firefox.

The preset loads at the next Firefox start and is applied again at every start. System policies can override it. Firefox Sync may copy some settings to your other devices.";
const MARK: &str = "LinuxCraft Firefox preset";
const BEGIN: &str = "// Begin LinuxCraft Firefox preset\n";
const END: &str = "// End LinuxCraft Firefox preset\n";
const MAX_BYTES: u64 = 4 * 1024 * 1024;

const PRESET: &[(&str, &str)] = &[
    ("dom.security.https_only_mode", "true"),
    ("privacy.globalprivacycontrol.enabled", "true"),
    ("signon.autofillForms", "false"),
    ("network.auth.subresource-http-auth-allow", "1"),
    ("network.IDN_show_punycode", "true"),
    ("pdfjs.enableScripting", "false"),
    ("browser.search.suggest.enabled", "false"),
    ("browser.urlbar.suggest.searches", "false"),
    ("network.prefetch-next", "false"),
    ("network.dns.disablePrefetch", "true"),
    ("network.http.speculative-parallel-limit", "0"),
    ("browser.urlbar.speculativeConnect.enabled", "false"),
    ("browser.places.speculativeConnect.enabled", "false"),
    ("media.peerconnection.ice.default_address_only", "true"),
];

pub fn list() -> Result<String, String> {
    Ok(usage(&roots()?))
}

pub fn preview(input: &str) -> Result<String, String> {
    Ok(plan(input, &roots()?)?.text)
}

// The caller shows the preview again and asks for confirmation first.
pub fn apply(input: &str) -> Result<(), String> {
    plan(input, &roots()?)?.run()?;
    println!("Done. Start Firefox to load the change.");
    Ok(())
}

struct Root {
    source: &'static str,
    base: PathBuf,
    folder: &'static str,
}

struct Change {
    path: PathBuf,
    before: Option<String>,
    after: Option<String>,
    backup: Option<PathBuf>,
}

struct Plan {
    changes: Vec<Change>,
    text: String,
}

fn roots() -> Result<Vec<Root>, String> {
    let dir = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let home = dir("HOME").ok_or("Cannot find your home folder.")?;
    let config = dir("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
    let root = |source, base: &Path, folder| Root {
        source,
        base: base.to_owned(),
        folder,
    };
    Ok(vec![
        root("home", &home, ".mozilla/firefox"),
        root("config", &config, "mozilla/firefox"),
        root(
            "flatpak",
            &home,
            ".var/app/org.mozilla.firefox/.mozilla/firefox",
        ),
        root(
            "flatpak-config",
            &home,
            ".var/app/org.mozilla.firefox/config/mozilla/firefox",
        ),
        root("snap", &home, "snap/firefox/common/.mozilla/firefox"),
    ])
}

fn valid_name(name: &str) -> bool {
    (1..=100).contains(&name.len())
        && !name.starts_with(['.', ' '])
        && !name.ends_with(' ')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" ._-".contains(&b))
}

fn profiles(root: &Root) -> Result<Vec<String>, String> {
    let text = read(&root.base.join(root.folder).join("profiles.ini"))?.unwrap_or_default();
    Ok(text
        .lines()
        .filter_map(|line| line.trim_end().strip_prefix("Path="))
        .filter(|name| valid_name(name))
        .map(str::to_owned)
        .collect())
}

fn usage(roots: &[Root]) -> String {
    let found: Vec<_> = roots
        .iter()
        .flat_map(|root| {
            let names = profiles(root).unwrap_or_default();
            names
                .into_iter()
                .map(move |name| format!("{}/{name}", root.source))
        })
        .collect();
    if found.is_empty() {
        format!("{SYNTAX} No supported Firefox profiles were found.")
    } else {
        format!("{SYNTAX} Profiles:\n{}", found.join("\n"))
    }
}

fn profile(target: &str, roots: &[Root]) -> Result<PathBuf, String> {
    let (root, name) = target
        .split_once('/')
        .and_then(|(source, name)| Some((roots.iter().find(|r| r.source == source)?, name)))
        .filter(|(_, name)| valid_name(name))
        .ok_or_else(|| usage(roots))?;
    let mut path = root.base.clone();
    let mut meta = fs::metadata(&path);
    for part in root.folder.split('/').chain([name]) {
        check_dir(&path, meta)?;
        path.push(part);
        meta = fs::symlink_metadata(&path);
    }
    check_dir(&path, meta)?;
    if !profiles(root)?.iter().any(|p| p == name) {
        return Err(format!("{name} is not listed in profiles.ini."));
    }
    Ok(path)
}

fn check_dir(path: &Path, meta: io::Result<fs::Metadata>) -> Result<(), String> {
    let meta = meta.map_err(|e| format!("Cannot open {}. {e}", path.display()))?;
    if meta.is_dir() && private(&meta) {
        Ok(())
    } else {
        Err(format!(
            "{} must be a folder that you own. Links and write access for everyone are not allowed.",
            path.display()
        ))
    }
}

#[cfg(unix)]
fn private(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    (meta.is_dir() || meta.nlink() == 1)
        && meta.mode() & 0o002 == 0
        && fs::metadata("/proc/self").is_ok_and(|me| me.uid() == meta.uid())
}

#[cfg(not(unix))]
fn private(_: &fs::Metadata) -> bool {
    true
}

fn read(path: &Path) -> Result<Option<String>, String> {
    let failed = |e: io::Error| format!("Cannot read {}. {e}", path.display());
    let meta = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        meta => meta.map_err(failed)?,
    };
    if !meta.is_file() || !private(&meta) || meta.permissions().readonly() {
        return Err(format!(
            "{} must be a regular, writable file that you own. Links and write access for everyone are not allowed.",
            path.display()
        ));
    }
    let mut data = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut data))
        .map_err(failed)?;
    String::from_utf8(data)
        .ok()
        .filter(|text| text.len() as u64 <= MAX_BYTES && !text.contains('\0'))
        .map(Some)
        .ok_or_else(|| {
            format!(
                "{} must be UTF-8 text of at most 4 MiB without null characters.",
                path.display()
            )
        })
}

fn simple(value: &str) -> bool {
    matches!(value, "true" | "false") || value.parse::<i32>().is_ok_and(|n| n.to_string() == value)
}

// Firefox writes each preference in prefs.js on its own line.
fn current<'a>(prefs: &'a str, key: &str) -> Result<Option<&'a str>, String> {
    let start = format!("user_pref(\"{key}\",");
    let mut found = prefs
        .lines()
        .filter_map(|line| line.strip_prefix(start.as_str()));
    let Some(value) = found.next() else {
        return Ok(None);
    };
    value
        .trim_start()
        .strip_suffix(");")
        .filter(|value| simple(value) && found.next().is_none())
        .map(Some)
        .ok_or_else(|| format!("prefs.js has an unexpected entry for {key}."))
}

fn set(prefs: &str, key: &str, value: Option<&str>) -> String {
    let start = format!("user_pref(\"{key}\",");
    let mut text: String = prefs
        .split_inclusive('\n')
        .filter(|line| !line.starts_with(start.as_str()))
        .collect();
    if let Some(value) = value {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text += &format!("{start} {value});\n");
    }
    text
}

// Firefox would skip a block that follows an open comment, string or statement.
fn closed(text: &str) -> bool {
    let (mut rest, mut open) = (text.trim_start(), false);
    while let Some(c) = rest.chars().next() {
        let end = if c == '#' || rest.starts_with("//") {
            Some(rest.find('\n').unwrap_or(rest.len()))
        } else if let Some(comment) = rest.strip_prefix("/*") {
            comment.find("*/").map(|n| n + 4)
        } else {
            open = c != ';';
            if matches!(c, '"' | '\'') {
                let mut escaped = false;
                let quote = rest[1..].find(|x: char| {
                    let hit = x == c && !escaped;
                    escaped = x == '\\' && !escaped;
                    hit
                });
                quote.map(|n| n + 2)
            } else {
                Some(c.len_utf8())
            }
        };
        let Some(end) = end else { return false };
        rest = rest[end..].trim_start();
    }
    !open
}

// Each line also keeps the earlier value, because Firefox copies user.js into prefs.js.
fn parse(line: &str) -> Option<(&str, &str, Option<&str>)> {
    let (key, rest) = line.strip_prefix("user_pref(\"")?.split_once("\", ")?;
    let (value, before) = rest.split_once("); // before: ")?;
    let before = Some(before).filter(|b| *b != "default");
    (key.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && simple(value)
        && before.is_none_or(simple))
    .then_some((key, value, before))
}

// Return the file without the block, and the text inside the block.
fn split(text: &str) -> Option<(String, &str)> {
    let (head, tail) = text.split_once(BEGIN)?;
    let (body, tail) = tail.split_once(END)?;
    if !(head.is_empty() || head.ends_with('\n'))
        || body.is_empty()
        || [head, body, tail].iter().any(|s| s.contains(MARK))
        || body.lines().any(|line| parse(line).is_none())
    {
        return None;
    }
    let mut rest = head.strip_suffix('\n').unwrap_or(head).to_owned();
    if !tail.is_empty() && !rest.is_empty() && !rest.ends_with('\n') {
        rest.push('\n');
    }
    Some((rest + tail, body))
}

fn plan(input: &str, roots: &[Root]) -> Result<Plan, String> {
    let (action, target) = input
        .split_once(' ')
        .filter(|(action, _)| matches!(*action, "preset" | "undo"))
        .ok_or_else(|| usage(roots))?;
    let dir = profile(target, roots)?;
    // Firefox keeps this link while it uses the profile and rewrites prefs.js when it closes.
    if !fs::symlink_metadata(dir.join("lock")).is_err_and(|e| e.kind() == ErrorKind::NotFound) {
        return Err(
            "Close Firefox first. If it crashed, start it with this profile and close it normally."
                .into(),
        );
    }
    let prefs_path = dir.join("prefs.js");
    let user_path = dir.join("user.js");
    let prefs = read(&prefs_path)?.ok_or("Start Firefox with this profile once, then close it.")?;
    let user = read(&user_path)?;
    if action == "preset" {
        plan_preset(user_path, user, &prefs)
    } else {
        plan_undo(user_path, user, prefs_path, prefs)
    }
}

fn plan_preset(path: PathBuf, user: Option<String>, prefs: &str) -> Result<Plan, String> {
    let text = user.as_deref().unwrap_or_default();
    if text.contains(MARK) {
        return Err("user.js already contains the preset. Undo it first.".into());
    }
    if !closed(text) {
        return Err(
            "user.js ends inside a comment, string or statement. Correct it by hand first.".into(),
        );
    }
    let mut block = BEGIN.to_owned();
    for (key, value) in PRESET {
        let before = current(prefs, key)?.unwrap_or("default");
        block += &format!("user_pref(\"{key}\", {value}); // before: {before}\n");
    }
    block += END;
    let gap = if text.is_empty() { "" } else { "\n" };
    let after = format!("{text}{gap}{block}");
    let change = Change::new(path, user, Some(after))?;
    let text = format!(
        "This block will be added at the end of {}:\n\n{block}\n{}\n\n{LIMITS}\n\nUndo needs this block. Do not edit it.",
        change.path.display(),
        change.backup_note()
    );
    Ok(Plan {
        changes: vec![change],
        text,
    })
}

fn plan_undo(
    path: PathBuf,
    user: Option<String>,
    prefs_path: PathBuf,
    prefs: String,
) -> Result<Plan, String> {
    let text = user
        .as_deref()
        .filter(|text| text.contains(MARK))
        .ok_or("user.js does not contain the preset.")?;
    let (rest, body) = split(text).ok_or(
        "The preset in user.js was edited. Restore its original text or remove it by hand.",
    )?;
    let (mut restored, mut notes) = (prefs.clone(), String::new());
    for (key, value, before) in body.lines().filter_map(parse) {
        let now = current(&prefs, key)?;
        if now == before {
            continue;
        }
        // Firefox leaves out values that match its defaults.
        let shown = now.unwrap_or("default");
        if now.unwrap_or(value) == value {
            restored = set(&restored, key, before);
            notes += &format!("{key}: {shown} -> {}\n", before.unwrap_or("default"));
        } else {
            notes += &format!("{key}: stays {shown}, changed after the preset\n");
        }
    }
    if notes.is_empty() {
        notes = "No changes. The earlier values are already there.\n".into();
    }
    let removal = format!(
        "This block will be removed from {}:\n\n{BEGIN}{body}{END}",
        path.display()
    );
    let after = Some(rest).filter(|rest| !rest.is_empty());
    let deleted = if after.is_none() {
        "\nThe file has no other content and will be deleted.\n"
    } else {
        ""
    };
    let mut text = format!(
        "{removal}{deleted}\nValues in {}:\n\n{notes}",
        prefs_path.display()
    );
    // Restore prefs.js first. If the second step fails, undo can run again.
    let mut changes = Vec::new();
    if restored != prefs {
        changes.push(Change::new(prefs_path, Some(prefs), Some(restored))?);
    }
    changes.push(Change::new(path, user, after)?);
    for change in &changes {
        text += &format!("\n{}", change.backup_note());
    }
    text += "\n\nUndo does not reverse other data that Firefox saved while the preset was active.";
    Ok(Plan { changes, text })
}

impl Change {
    fn new(path: PathBuf, before: Option<String>, after: Option<String>) -> Result<Self, String> {
        if after.as_ref().is_some_and(|s| s.len() as u64 > MAX_BYTES) {
            return Err(format!("{} would exceed 4 MiB.", path.display()));
        }
        let backup = if before.is_some() {
            // Numbered names keep the preview stable.
            let free = (1..=99)
                .map(|n| path.with_extension(format!("js.linuxcraft-backup-{n}")))
                .find(|p| fs::symlink_metadata(p).is_err_and(|e| e.kind() == ErrorKind::NotFound));
            Some(free.ok_or("Move old LinuxCraft backups out of the profile folder first.")?)
        } else {
            None
        };
        Ok(Self {
            path,
            before,
            after,
            backup,
        })
    }

    fn backup_note(&self) -> String {
        match &self.backup {
            Some(path) => format!("Backup: {}", path.display()),
            None => "The file does not exist yet, so it needs no backup.".into(),
        }
    }

    fn write(&self) -> Result<(), String> {
        let failed = |e: io::Error| format!("Cannot save {}. {e}", self.path.display());
        let dir = self.path.parent().ok_or("No profile folder.")?;
        let save = |path: &Path, text: &str, replace: bool| -> io::Result<()> {
            let mut file = tempfile::NamedTempFile::new_in(dir)?;
            file.write_all(text.as_bytes())?;
            if self.before.is_some() {
                let mode = fs::metadata(&self.path)?.permissions();
                file.as_file().set_permissions(mode)?;
            }
            file.as_file().sync_all()?;
            let saved = if replace {
                file.persist(path)
            } else {
                file.persist_noclobber(path)
            };
            saved.map(drop).map_err(|e| e.error)
        };
        if let (Some(text), Some(backup)) = (&self.before, &self.backup) {
            save(backup, text, false).map_err(failed)?;
        }
        if read(&self.path)? != self.before {
            return Err(format!(
                "{} changed during the operation and was left alone. Review it again.",
                self.path.display()
            ));
        }
        let saved = match &self.after {
            Some(text) => save(&self.path, text, self.before.is_some()),
            None => fs::remove_file(&self.path),
        };
        saved.map_err(failed)?;
        #[cfg(unix)]
        fs::File::open(dir)
            .and_then(|d| d.sync_all())
            .map_err(|e| {
                format!(
                    "{} was changed, but the folder could not be synced. {e}",
                    self.path.display()
                )
            })?;
        Ok(())
    }
}

impl Plan {
    fn run(&self) -> Result<(), String> {
        for (i, change) in self.changes.iter().enumerate() {
            change.write().map_err(|e| {
                if i > 0 {
                    format!("{e}\nprefs.js was already restored. Run undo again.")
                } else {
                    e
                }
            })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAME: &str = "abcd.default-release";
    const PREFS: &str = "// Mozilla User Preferences\n\nuser_pref(\"a.b\", \"x\");\nuser_pref(\"network.prefetch-next\", true);\nuser_pref(\"signon.autofillForms\", false);\n";

    fn setup(user: Option<&str>) -> (tempfile::TempDir, Vec<Root>, PathBuf) {
        let base = tempfile::tempdir().unwrap();
        let folder = base.path().join(".mozilla/firefox");
        let dir = folder.join(NAME);
        fs::create_dir_all(&dir).unwrap();
        let ini = format!("[Profile0]\nName=default\nIsRelative=1\nPath={NAME}\n");
        fs::write(folder.join("profiles.ini"), ini).unwrap();
        fs::write(dir.join("prefs.js"), PREFS).unwrap();
        if let Some(text) = user {
            fs::write(dir.join("user.js"), text).unwrap();
        }
        let roots = vec![Root {
            source: "home",
            base: base.path().to_owned(),
            folder: ".mozilla/firefox",
        }];
        (base, roots, dir)
    }

    fn go(action: &str, roots: &[Root]) -> Result<Plan, String> {
        plan(&format!("{action} home/{NAME}"), roots)
    }

    // Copy the preset into prefs.js, as Firefox does at startup.
    fn start_firefox(dir: &Path) {
        let mut prefs = fs::read_to_string(dir.join("prefs.js")).unwrap();
        for (key, value) in PRESET {
            prefs = set(&prefs, key, Some(value));
        }
        fs::write(dir.join("prefs.js"), prefs).unwrap();
    }

    #[test]
    fn undo_restores_both_files() {
        for user in [
            None,
            Some("\n"),
            Some("user_pref('x', 1);"),
            Some("// é\r\n"),
        ] {
            let (_base, roots, dir) = setup(user);
            let review = go("preset", &roots).unwrap();
            assert!(
                review
                    .text
                    .contains("prefetch-next\", false); // before: true")
            );
            assert_eq!(review.text, go("preset", &roots).unwrap().text);
            assert_eq!(
                fs::read_to_string(dir.join("user.js")).ok().as_deref(),
                user
            );
            review.run().unwrap();
            assert!(go("preset", &roots).is_err());
            let backup = fs::read_to_string(dir.join("user.js.linuxcraft-backup-1"));
            assert_eq!(backup.ok().as_deref(), user);

            start_firefox(&dir);
            let undo = go("undo", &roots).unwrap();
            assert!(undo.text.contains("network.prefetch-next: false -> true"));
            undo.run().unwrap();
            assert_eq!(
                fs::read_to_string(dir.join("user.js")).ok().as_deref(),
                user
            );
            let prefs = fs::read_to_string(dir.join("prefs.js")).unwrap();
            for (key, _) in PRESET {
                assert_eq!(current(&prefs, key), current(PREFS, key), "{key}");
            }
            assert!(prefs.contains("user_pref(\"a.b\", \"x\");\n"));
            assert!(dir.join("prefs.js.linuxcraft-backup-1").exists());
            assert!(go("undo", &roots).is_err());
        }
    }

    #[test]
    fn undo_keeps_later_changes() {
        let (_base, roots, dir) = setup(Some("a"));
        assert!(go("preset", &roots).is_err());
        fs::write(dir.join("user.js"), "// mine").unwrap();
        go("preset", &roots).unwrap().run().unwrap();
        start_firefox(&dir);
        let path = dir.join("prefs.js");
        let key = "network.http.speculative-parallel-limit";
        let prefs = fs::read_to_string(&path).unwrap();
        fs::write(&path, set(&prefs, key, Some("7"))).unwrap();
        let user = fs::read_to_string(dir.join("user.js")).unwrap();
        fs::write(dir.join("user.js"), user + "// later\n").unwrap();
        go("undo", &roots).unwrap().run().unwrap();
        let prefs = fs::read_to_string(&path).unwrap();
        assert_eq!(current(&prefs, key), Ok(Some("7")));
        assert_eq!(
            fs::read_to_string(dir.join("user.js")).unwrap(),
            "// mine\n// later\n"
        );
    }

    #[test]
    fn rejects_bad_input_and_open_profiles() {
        let (_base, roots, dir) = setup(None);
        for input in [
            "",
            "preset",
            "remove home/abcd.default-release",
            "preset abcd.default-release",
            "preset snap/abcd.default-release",
            "preset home/../firefox",
            "preset home/other",
            "preset  home/abcd.default-release",
            "preset home/abcd.default-release\n",
        ] {
            assert!(plan(input, &roots).is_err(), "{input:?}");
        }
        assert!(usage(&roots).contains("home/abcd.default-release"));
        fs::create_dir(dir.with_file_name("other")).unwrap();
        assert!(plan("preset home/other", &roots).is_err());

        fs::write(dir.join("lock"), "").unwrap();
        assert!(go("preset", &roots).is_err());
        fs::remove_file(dir.join("lock")).unwrap();
        fs::write(
            dir.join("prefs.js"),
            "user_pref(\"signon.autofillForms\", \"x\");\n",
        )
        .unwrap();
        assert!(go("preset", &roots).is_err());
        fs::remove_file(dir.join("prefs.js")).unwrap();
        assert!(go("preset", &roots).is_err());
    }

    #[test]
    fn rejects_changed_files() {
        let (_base, roots, dir) = setup(Some("// a\n"));
        let path = dir.join("user.js");
        let review = go("preset", &roots).unwrap();
        fs::write(&path, "// b\n").unwrap();
        assert!(review.run().is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "// b\n");

        go("preset", &roots).unwrap().run().unwrap();
        let text = fs::read_to_string(&path).unwrap();
        for broken in [
            text.replace("before: true", "before: maybe"),
            text.replace(END, ""),
            format!("{text}{text}"),
        ] {
            fs::write(&path, broken).unwrap();
            assert!(go("undo", &roots).is_err());
        }
        for unsafe_data in [&b"\xff"[..], b"a\0;", &vec![b' '; MAX_BYTES as usize + 1]] {
            fs::write(&path, unsafe_data).unwrap();
            assert!(go("preset", &roots).is_err());
        }
    }

    #[test]
    fn finds_open_syntax() {
        for (text, expected) in [
            ("", true),
            (
                "# '\n// /*\n/* ; ' */ user_pref(\"a\\\"//\", 'é;'); // end",
                true,
            ),
            ("/* open", false),
            ("user_pref(\"a", false),
            ("user_pref(\"a\", 1)", false),
            ("user_pref(\"a\", 1) // ;", false),
        ] {
            assert_eq!(closed(text), expected, "{text}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn rejects_unsafe_files_and_keeps_permissions() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let (_base, roots, dir) = setup(Some("// a\n"));
        let (path, real) = (dir.join("user.js"), dir.join("real.js"));
        let mode = |path: &Path, bits| {
            fs::set_permissions(path, fs::Permissions::from_mode(bits)).unwrap();
        };
        for bits in [0o602, 0o400] {
            mode(&path, bits);
            assert!(go("preset", &roots).is_err());
        }
        mode(&path, 0o640);
        fs::rename(&path, &real).unwrap();
        symlink(&real, &path).unwrap();
        assert!(go("preset", &roots).is_err());
        fs::remove_file(&path).unwrap();
        fs::hard_link(&real, &path).unwrap();
        assert!(go("preset", &roots).is_err());
        fs::remove_file(&real).unwrap();
        go("preset", &roots).unwrap().run().unwrap();
        for name in ["user.js", "user.js.linuxcraft-backup-1"] {
            let meta = fs::metadata(dir.join(name)).unwrap();
            assert_eq!(meta.permissions().mode() & 0o777, 0o640);
        }

        let moved = dir.with_file_name("moved");
        fs::rename(&dir, &moved).unwrap();
        symlink(&moved, &dir).unwrap();
        assert!(go("undo", &roots).is_err());
    }
}
