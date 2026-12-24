// Made by Nordan
use super::settings::now;
use crate::catalog::{Mode, Step};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::{env, fs};

const BEGIN: &str = "Begin LinuxCraft settings";
const END: &str = "End LinuxCraft settings";
const MAX_BYTES: u64 = 1024 * 1024;

type Settings = BTreeMap<String, String>;

#[derive(Debug, Clone)]
pub(super) struct Review {
    path: PathBuf,
    backup: PathBuf,
    before: String,
    after: String,
    block: String,
    undo: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Syntax {
    Lua,
    Legacy,
}

pub(super) fn review(steps: &[Step], undo: bool) -> Result<Review, String> {
    let dirs = user_dirs(env::var_os("XDG_CONFIG_HOME"), env::var_os("HOME"));
    if undo {
        return prepare_undo(&dirs, now());
    }
    check_session(env::var_os("HYPRLAND_CMD"), env::var_os("HYPRLAND_CONFIG"))?;
    let system: Vec<_> = env::split_paths(&env::var_os("XDG_CONFIG_DIRS").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .chain([PathBuf::from("/etc/xdg")])
        .collect();
    prepare(steps, &dirs, &system, now())
}

impl Review {
    pub(super) fn describe(&self) -> String {
        let action = if self.undo {
            "This block will be removed from"
        } else {
            "This block will be saved at the end of"
        };
        format!(
            "{action} {}:\n\n{}\nBackup: {}\n\nLinuxCraft will not reload Hyprland. The change loads at the next login or after hyprctl reload. Until then, Hyprland may not notice other edits to this file.",
            self.path.display(),
            self.block,
            self.backup.display()
        )
    }

    pub(super) fn apply(&self) -> Result<String, String> {
        let failed = |e: std::io::Error| format!("Cannot save {}. {e}", self.path.display());
        let changed = || {
            format!(
                "{} changed after the review. Nothing was saved. Review it again.",
                self.path.display()
            )
        };
        if load(&self.path)? != self.before {
            return Err(changed());
        }
        let dir = self.path.parent().ok_or("No Hyprland config folder.")?;
        let meta = fs::symlink_metadata(&self.path).map_err(failed)?;
        let mut file = tempfile::NamedTempFile::new_in(dir).map_err(failed)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if file.as_file().metadata().map_err(failed)?.uid() != meta.uid() {
                return Err(format!("{} belongs to another user.", self.path.display()));
            }
        }
        file.write_all(self.after.as_bytes()).map_err(failed)?;
        file.as_file()
            .set_permissions(meta.permissions())
            .map_err(failed)?;
        file.as_file().sync_all().map_err(failed)?;

        // Hyprland watches the inode. A hard link keeps it alive as the backup, so replacing
        // the file does not trigger an automatic reload. It also never overwrites a backup.
        fs::hard_link(&self.path, &self.backup)
            .map_err(|e| format!("Cannot create {}. {e}", self.backup.display()))?;
        let same = fs::symlink_metadata(&self.backup).is_ok_and(|m| m.is_file())
            && fs::read(&self.backup).is_ok_and(|data| data == self.before.as_bytes());
        if !same {
            let _ = fs::remove_file(&self.backup);
            return Err(changed());
        }
        if let Err(e) = file.persist(&self.path) {
            let _ = fs::remove_file(&self.backup);
            return Err(failed(e.error));
        }
        Ok(format!(
            "{} {}.\nBackup: {}",
            if self.undo {
                "Removed LinuxCraft settings from"
            } else {
                "Saved Hyprland settings to"
            },
            self.path.display(),
            self.backup.display()
        ))
    }
}

impl Syntax {
    fn file(self) -> &'static str {
        match self {
            Self::Lua => "hyprland.lua",
            Self::Legacy => "hyprland.conf",
        }
    }

    fn marks(self) -> (String, String) {
        let comment = if self == Self::Lua { "--" } else { "#" };
        (format!("{comment} {BEGIN}\n"), format!("{comment} {END}\n"))
    }

    // Match the option names that Step uses for eval and keyword.
    fn name(self, key: &str) -> String {
        match self {
            Self::Lua => key.replace(':', ".").replace('-', "_"),
            Self::Legacy => key.into(),
        }
    }

    fn line(self, key: &str, value: &str) -> String {
        match self {
            Self::Lua => format!(r#"hl.config({{["{key}"]={value}}})"#),
            Self::Legacy => format!("{key} = {value}"),
        }
    }

    fn parse(self, line: &str) -> Option<(&str, &str)> {
        let (key, value) = match self {
            Self::Lua => line
                .strip_prefix(r#"hl.config({[""#)?
                .strip_suffix("})")?
                .split_once(r#""]="#)?,
            Self::Legacy => line.split_once(" = ")?,
        };
        self.valid(key, value).then_some((key, value))
    }

    // Accept only plain option names, switches and non-negative decimal numbers.
    fn valid(self, key: &str, value: &str) -> bool {
        let separator = if self == Self::Lua { '.' } else { ':' };
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let (whole, fraction) = value.split_once('.').unwrap_or((value, "0"));
        key.contains(separator)
            && key.split(separator).all(|part| {
                !part.is_empty()
                    && part.bytes().all(|b| {
                        b.is_ascii_lowercase() || b == b'_' || (b == b'-' && self == Self::Legacy)
                    })
            })
            && (matches!(value, "true" | "false") || (digits(whole) && digits(fraction)))
    }

    fn block(self, settings: &Settings) -> String {
        let (begin, end) = self.marks();
        let lines: String = settings
            .iter()
            .map(|(key, value)| self.line(key, value) + "\n")
            .collect();
        begin + &lines + &end
    }

    // Return the file without our block and the settings the block held.
    fn split(self, text: &str) -> Result<(String, Settings), String> {
        let marked = |s: &str| s.contains(BEGIN) || s.contains(END);
        if !marked(text) {
            return Ok((text.into(), Settings::new()));
        }
        self.split_block(text, marked).ok_or_else(|| {
            format!(
                "The LinuxCraft block in {} was edited. Remove it by hand and try again.",
                self.file()
            )
        })
    }

    fn split_block(self, text: &str, marked: impl Fn(&str) -> bool) -> Option<(String, Settings)> {
        let (begin, end) = self.marks();
        let (before, tail) = text.split_once(&begin)?;
        let (body, after) = tail.split_once(&end)?;
        let whole_lines = |s: &str| s.is_empty() || s.ends_with('\n');
        if !whole_lines(before)
            || !whole_lines(body)
            || [before, body, after].into_iter().any(marked)
        {
            return None;
        }
        let settings: Settings = body
            .lines()
            .map(|line| self.parse(line).map(|(k, v)| (k.into(), v.into())))
            .collect::<Option<_>>()?;
        if settings.is_empty() {
            return None;
        }
        // Saving adds one newline before the block, even when the file already ends with one.
        let mut rest = before.strip_suffix('\n').unwrap_or(before).to_owned();
        if !after.is_empty() && !rest.is_empty() && !rest.ends_with('\n') {
            rest.push('\n');
        }
        rest.push_str(after);
        Some((rest, settings))
    }

    // None means that a line added at the end might not run at the top level.
    fn check_end(self, text: &str) -> Option<()> {
        match self {
            Self::Lua => check_lua(text),
            Self::Legacy => check_legacy(text),
        }
    }
}

// Length of a Lua long bracket at the start of the text. The inner None means it never closes.
fn long_bracket(text: &str) -> Option<Option<usize>> {
    let inner = text.strip_prefix('[')?;
    let level = inner.len() - inner.trim_start_matches('=').len();
    if !inner[level..].starts_with('[') {
        return None;
    }
    let start = level + 2;
    let close = format!("]{}]", "=".repeat(level));
    Some(text[start..].find(&close).map(|n| start + n + close.len()))
}

fn check_lua(text: &str) -> Option<()> {
    let word_byte = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_' || *b >= 0x80;
    let bytes = text.as_bytes();
    // Lua skips a first line that starts with a hash.
    let mut i = if text.starts_with('#') {
        text.find('\n').unwrap_or(text.len())
    } else {
        0
    };
    // One entry per open block. True marks a function, where return is harmless.
    let mut blocks = Vec::new();
    while let Some(byte) = bytes.get(i) {
        let tail = text.get(i..)?;
        if let Some(comment) = tail.strip_prefix("--") {
            i += 2 + match long_bracket(comment) {
                Some(length) => length?,
                None => comment.find('\n').unwrap_or(comment.len()),
            };
        } else if let Some(length) = long_bracket(tail) {
            i += length?;
        } else if matches!(byte, b'"' | b'\'') {
            i += 1;
            while bytes.get(i)? != byte {
                i += if bytes[i] == b'\\' { 2 } else { 1 };
            }
            i += 1;
        } else if word_byte(byte) {
            let length = tail.as_bytes().iter().take_while(|b| word_byte(b)).count();
            match &tail[..length] {
                "function" => blocks.push(true),
                "if" | "do" | "repeat" => blocks.push(false),
                "end" | "until" => {
                    blocks.pop()?;
                }
                "return" if !blocks.contains(&true) => return None,
                _ => (),
            }
            i += length;
        } else {
            i += 1;
        }
    }
    blocks.is_empty().then_some(())
}

fn check_legacy(text: &str) -> Option<()> {
    if text.trim_end().ends_with('\\') {
        return None;
    }
    let (mut categories, mut conditions) = (0_usize, 0_usize);
    for line in text.replace("\\\n", "").lines() {
        let line = line.trim();
        if let Some(comment) = line.strip_prefix('#') {
            let mut words = comment.split_whitespace();
            if words.next().is_some_and(|w| w.starts_with("hyprlang")) {
                match words.find(|w| matches!(*w, "noerror" | "endif" | "if")) {
                    Some("if") => conditions += 1,
                    Some("endif") => conditions = conditions.checked_sub(1)?,
                    _ => (),
                }
            }
            continue;
        }
        // A double hash is an escaped hash.
        let line = line.replace("##", "");
        let code = line.split('#').next().unwrap_or_default().trim();
        if code.contains('=') {
            continue;
        }
        if code.ends_with('{') {
            categories += 1;
        } else if code == "}" {
            categories = categories.checked_sub(1)?;
        }
    }
    (categories == 0 && conditions == 0).then_some(())
}

fn user_dirs(config: Option<OsString>, home: Option<OsString>) -> Vec<PathBuf> {
    let absolute = |value: Option<OsString>| value.map(PathBuf::from).filter(|p| p.is_absolute());
    absolute(config)
        .into_iter()
        .chain(absolute(home).map(|p| p.join(".config")))
        .collect()
}

// Hyprland exports its command line to programs it starts. They also inherit HYPRLAND_CONFIG.
fn check_session(command: Option<OsString>, config: Option<OsString>) -> Result<(), String> {
    let command = command
        .and_then(|c| c.into_string().ok())
        .ok_or("Cannot confirm which config Hyprland uses. Open LinuxCraft from Hyprland.")?;
    if config.is_some()
        || command
            .split_whitespace()
            .any(|word| word == "-c" || word.starts_with("--config") || word == "--safe-mode")
    {
        return Err(
            "Hyprland uses a custom config or safe mode. LinuxCraft edits only the default config."
                .into(),
        );
    }
    Ok(())
}

fn settings(steps: &[Step]) -> Result<(Syntax, Settings), String> {
    let mut syntax = None;
    let mut settings = Settings::new();
    for step in steps {
        let unknown = || format!("Cannot save this setting: {}", step.line());
        let (Mode::Tweak, "hyprctl", [method, key, value]) =
            (step.mode, step.program, step.args.as_slice())
        else {
            return Err(unknown());
        };
        let next = match *method {
            "eval" => Syntax::Lua,
            "keyword" => Syntax::Legacy,
            _ => return Err(unknown()),
        };
        if syntax.replace(next).is_some_and(|old| old != next) {
            return Err("Cannot mix Lua and legacy settings.".into());
        }
        let key = next.name(key);
        if !next.valid(&key, value) {
            return Err(unknown());
        }
        settings.insert(key, (*value).into());
    }
    syntax
        .map(|syntax| (syntax, settings))
        .ok_or_else(|| "No Hyprland settings to save.".into())
}

// Follow Hyprland's lookup order. System files belong to other software.
fn locate(syntax: Syntax, dirs: &[PathBuf], system: &[PathBuf]) -> Result<PathBuf, String> {
    let find = |dirs: &[PathBuf], syntax: Syntax| {
        dirs.iter()
            .map(|dir| dir.join("hypr").join(syntax.file()))
            .find(|path| fs::symlink_metadata(path).is_ok())
    };
    if syntax == Syntax::Legacy
        && let Some(lua) = find(dirs, Syntax::Lua).or_else(|| find(system, Syntax::Lua))
    {
        return Err(format!(
            "Found {}. Hyprland 0.55 and later load it and ignore hyprland.conf.",
            lua.display()
        ));
    }
    find(dirs, syntax)
        .ok_or_else(|| format!("No {} in your Hyprland config folder.", syntax.file()))
}

fn load(path: &Path) -> Result<String, String> {
    let failed = |e: std::io::Error| format!("Cannot read {}. {e}", path.display());
    for dir in path.ancestors().skip(1).take(2) {
        if !fs::symlink_metadata(dir).map_err(failed)?.is_dir() {
            return Err(format!(
                "{} is a link. Edit your config by hand.",
                dir.display()
            ));
        }
    }
    let meta = fs::symlink_metadata(path).map_err(failed)?;
    #[cfg(unix)]
    let single = std::os::unix::fs::MetadataExt::nlink(&meta) == 1;
    #[cfg(not(unix))]
    let single = true;
    if !meta.is_file() || !single {
        return Err(format!(
            "{} is a link or special file. Edit your config by hand.",
            path.display()
        ));
    }
    if meta.permissions().readonly() || meta.len() > MAX_BYTES {
        return Err(format!("{} is read-only or too large.", path.display()));
    }
    String::from_utf8(fs::read(path).map_err(failed)?)
        .map_err(|_| format!("{} is not valid UTF-8.", path.display()))
}

fn backup_path(path: &Path, time: u64) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".linuxcraft-{time}.bak"));
    name.into()
}

fn prepare(
    steps: &[Step],
    dirs: &[PathBuf],
    system: &[PathBuf],
    time: u64,
) -> Result<Review, String> {
    let (syntax, changes) = settings(steps)?;
    let path = locate(syntax, dirs, system)?;
    let before = load(&path)?;
    let (rest, mut saved) = syntax.split(&before)?;
    syntax.check_end(&rest).ok_or_else(|| {
        format!(
            "Cannot safely add settings to {}. Check it for a return statement or an unfinished block.",
            path.display()
        )
    })?;
    saved.extend(changes);
    let block = syntax.block(&saved);
    let after = format!("{rest}\n{block}");
    if after == before {
        return Err("These settings are already saved.".into());
    }
    Ok(Review {
        backup: backup_path(&path, time),
        path,
        before,
        after,
        block,
        undo: false,
    })
}

fn prepare_undo(dirs: &[PathBuf], time: u64) -> Result<Review, String> {
    let mut problem = None;
    for syntax in [Syntax::Lua, Syntax::Legacy] {
        for dir in dirs {
            let path = dir.join("hypr").join(syntax.file());
            if fs::symlink_metadata(&path).is_err() {
                continue;
            }
            let before = match load(&path) {
                Ok(text) => text,
                Err(e) => {
                    problem.get_or_insert(e);
                    continue;
                }
            };
            let (after, saved) = syntax.split(&before)?;
            if saved.is_empty() {
                continue;
            }
            return Ok(Review {
                backup: backup_path(&path, time),
                path,
                before,
                after,
                block: syntax.block(&saved),
                undo: true,
            });
        }
    }
    Err(problem.unwrap_or_else(|| "No saved LinuxCraft settings found.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(method: &'static str, key: &'static str, value: &'static str) -> Step {
        Step {
            mode: Mode::Tweak,
            program: "hyprctl",
            args: vec![method, key, value],
        }
    }

    fn config(name: &str, text: &str) -> (tempfile::TempDir, Vec<PathBuf>, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("hypr");
        fs::create_dir(&dir).unwrap();
        let path = dir.join(name);
        fs::write(&path, text).unwrap();
        let dirs = vec![root.path().to_owned()];
        (root, dirs, path)
    }

    #[test]
    fn saves_merges_and_restores_both_formats() {
        for (method, name, original, first, second) in [
            (
                "eval",
                "hyprland.lua",
                "local function f() return 1 end",
                "\n-- Begin LinuxCraft settings\nhl.config({[\"input.touchpad.tap_to_click\"]=false})\n-- End LinuxCraft settings\n",
                "\n-- Begin LinuxCraft settings\nhl.config({[\"decoration.active_opacity\"]=0.95})\nhl.config({[\"input.touchpad.tap_to_click\"]=true})\n-- End LinuxCraft settings\n",
            ),
            (
                "keyword",
                "hyprland.conf",
                "general {\n  gaps_in = 5\n}\n",
                "\n# Begin LinuxCraft settings\ninput:touchpad:tap-to-click = false\n# End LinuxCraft settings\n",
                "\n# Begin LinuxCraft settings\ndecoration:active_opacity = 0.95\ninput:touchpad:tap-to-click = true\n# End LinuxCraft settings\n",
            ),
        ] {
            let (_root, dirs, path) = config(name, original);
            let tap = step(method, "input:touchpad:tap-to-click", "false");
            let review = prepare(std::slice::from_ref(&tap), &dirs, &[], 1).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
            assert!(review.describe().contains(first.trim_start()));
            review.apply().unwrap();
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                format!("{original}{first}")
            );
            assert_eq!(fs::read_to_string(&review.backup).unwrap(), original);
            assert!(prepare(&[tap], &dirs, &[], 2).is_err());

            let steps = [
                step(method, "input:touchpad:tap-to-click", "true"),
                step(method, "decoration:active_opacity", "0.95"),
            ];
            prepare(&steps, &dirs, &[], 2).unwrap().apply().unwrap();
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                format!("{original}{second}")
            );
            prepare_undo(&dirs, 3).unwrap().apply().unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
            assert!(prepare_undo(&dirs, 4).is_err());
        }
    }

    #[test]
    fn saved_lua_matches_the_applied_command() {
        let step = step("eval", "input:touchpad:tap-to-click", "false");
        let (syntax, saved) = settings(std::slice::from_ref(&step)).unwrap();
        let line = syntax.line("input.touchpad.tap_to_click", "false");
        assert_eq!(step.command().get_args().last().unwrap(), line.as_str());
        assert!(syntax.block(&saved).contains(&line));
    }

    #[test]
    fn keeps_user_lines_added_after_the_block() {
        let block = "# Begin LinuxCraft settings\ngeneral:gaps_in = 5\n# End LinuxCraft settings\n";
        let split = |text: String| Syntax::Legacy.split(&text).unwrap().0;
        assert_eq!(split(format!("a = 1\n\n{block}b = 2\n")), "a = 1\nb = 2\n");
        assert_eq!(split(format!("a = 1\n{block}b = 2\n")), "a = 1\nb = 2\n");
        for broken in [
            block.replace("= 5", "= 5 # mine"),
            block.replace("# End LinuxCraft settings\n", ""),
            format!("{block}{block}"),
        ] {
            assert!(Syntax::Legacy.split(&broken).is_err(), "{broken}");
        }
    }

    #[test]
    fn rejects_files_with_an_unsafe_end() {
        for (syntax, text, safe) in [
            (
                Syntax::Lua,
                "-- return\nx = \"return\" y = [[ return ]]",
                true,
            ),
            (
                Syntax::Lua,
                "for i = 1, 2 do f(function() return i end) end",
                true,
            ),
            (
                Syntax::Lua,
                "--[==[ if ]] ]==]\nif é then x = 'a\\'b' end",
                true,
            ),
            (Syntax::Lua, "return {}", false),
            (Syntax::Lua, "if x then return end", false),
            (Syntax::Lua, "if x then", false),
            (Syntax::Lua, "--[[ open", false),
            (Syntax::Legacy, "a { # note\nb = {\n}\n# } note", true),
            (
                Syntax::Legacy,
                "# hyprlang if X\na = 1\n# hyprlang endif",
                true,
            ),
            (Syntax::Legacy, "general {\n", false),
            (Syntax::Legacy, "# hyprlang if X\na = 1", false),
            (Syntax::Legacy, "a = 1 \\\n", false),
        ] {
            assert_eq!(syntax.check_end(text).is_some(), safe, "{text}");
        }
    }

    #[test]
    fn rejects_unknown_steps_and_custom_sessions() {
        for steps in [
            vec![],
            vec![step("reload", "general:gaps_in", "5")],
            vec![step("keyword", "exec", "true")],
            vec![step("keyword", "general:gaps_in", "5 # note")],
            vec![step("eval", "general:gaps_in", "f()")],
            vec![
                step("eval", "general:gaps_in", "5"),
                step("keyword", "general:gaps_in", "5"),
            ],
        ] {
            assert!(settings(&steps).is_err(), "{steps:?}");
        }
        let some = |s: &str| Some(OsString::from(s));
        assert!(check_session(some("/usr/bin/Hyprland --watchdog-fd 4"), None).is_ok());
        assert!(check_session(None, None).is_err());
        assert!(check_session(some("Hyprland"), some("/tmp/a.conf")).is_err());
        assert!(check_session(some("Hyprland -c /tmp/a.conf"), None).is_err());
        assert!(check_session(some("Hyprland --safe-mode"), None).is_err());
    }

    #[test]
    fn leaves_changed_or_shadowed_files_alone() {
        let (_root, dirs, path) = config("hyprland.conf", "a = 1\n");
        let steps = [step("keyword", "general:gaps_in", "5")];
        let review = prepare(&steps, &dirs, &[], 1).unwrap();
        fs::write(&path, "a = 2\n").unwrap();
        assert!(review.apply().is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "a = 2\n");
        assert!(!review.backup.exists());

        let review = prepare(&steps, &dirs, &[], 1).unwrap();
        fs::write(&review.backup, "older").unwrap();
        assert!(review.apply().is_err());
        assert_eq!(fs::read_to_string(&review.backup).unwrap(), "older");
        assert_eq!(fs::read_to_string(&path).unwrap(), "a = 2\n");

        fs::write(path.with_extension("lua"), "").unwrap();
        assert!(prepare(&steps, &dirs, &[], 2).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_linked_files_and_folders() {
        use std::os::unix::fs::symlink;
        let steps = [step("keyword", "general:gaps_in", "5")];
        let (root, dirs, path) = config("hyprland.conf", "a = 1\n");
        let real = root.path().join("real.conf");
        fs::rename(&path, &real).unwrap();
        symlink(&real, &path).unwrap();
        assert!(prepare(&steps, &dirs, &[], 1).is_err());
        fs::remove_file(&path).unwrap();
        fs::hard_link(&real, &path).unwrap();
        assert!(prepare(&steps, &dirs, &[], 1).is_err());

        let other = tempfile::tempdir().unwrap();
        fs::remove_file(&real).unwrap();
        symlink(root.path().join("hypr"), other.path().join("hypr")).unwrap();
        assert!(prepare(&steps, &[other.path().to_owned()], &[], 1).is_err());
        assert!(prepare(&steps, &dirs, &[], 1).is_ok());
    }
}
