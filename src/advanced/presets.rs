// Made by Nordan
// Built-in Hyprland appearance presets. Each one is a marked block of plain options at the end of
// the user's config. The block is separate from the one that gui::hyprsave writes.
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::{env, fs};

const BEGIN: &str = "Begin LinuxCraft preset";
const END: &str = "End LinuxCraft preset";
const MAX_BYTES: usize = 1024 * 1024;

// Every preset sets every key, so switching presets leaves nothing behind.
const KEYS: [&str; 16] = [
    "general:gaps_in",
    "general:gaps_out",
    "general:border_size",
    "general:col.active_border",
    "general:col.inactive_border",
    "decoration:rounding",
    "decoration:active_opacity",
    "decoration:inactive_opacity",
    "decoration:blur:enabled",
    "decoration:blur:size",
    "decoration:blur:passes",
    "decoration:shadow:enabled",
    "decoration:shadow:range",
    "decoration:dim_inactive",
    "decoration:dim_strength",
    "animations:enabled",
];

struct Preset {
    name: &'static str,
    detail: &'static str,
    values: [&'static str; KEYS.len()],
}

// Colors are RGBA hex values. A shorter number after them is the gradient angle in degrees.
#[rustfmt::skip]
const PRESETS: &[Preset] = &[
    Preset {
        name: "balanced",
        detail: "small gaps, soft corners, light blur and shadows",
        values: [
            "4", "10", "2", "5e9cffff 6fd3c1ff 45", "4a5060aa", "8", "1", "1",
            "true", "4", "2", "true", "8", "false", "0.1", "true",
        ],
    },
    Preset {
        name: "glass",
        detail: "wide gaps, round corners, translucent windows and strong blur",
        values: [
            "6", "16", "1", "ffffff99 9fc4ff99 60", "ffffff33", "14", "0.94", "0.86",
            "true", "8", "3", "true", "18", "false", "0.1", "true",
        ],
    },
    Preset {
        name: "focus",
        detail: "no gaps, thin borders, dimmed inactive windows and no animations",
        values: [
            "0", "0", "1", "e0a458ff", "33363dff", "0", "1", "1",
            "false", "4", "1", "false", "4", "true", "0.2", "false",
        ],
    },
    Preset {
        name: "light",
        detail: "small gaps with blur, shadows and animations off for slower graphics",
        values: [
            "3", "6", "2", "7fb685ff", "444a46ff", "0", "1", "1",
            "false", "4", "1", "false", "4", "false", "0.1", "false",
        ],
    },
    Preset {
        name: "contrast",
        detail: "thick yellow border on the active window, opaque windows and no effects",
        values: [
            "4", "8", "4", "ffd500ff", "6b6b6bff", "0", "1", "1",
            "false", "4", "1", "false", "4", "false", "0.1", "false",
        ],
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Syntax {
    Lua,
    Legacy,
}

struct Plan {
    path: PathBuf,
    backup: PathBuf,
    before: String,
    after: String,
    summary: String,
}

/// Describe the change without writing anything. The text stays the same until the config,
/// its backups or the session change, so callers can compare two previews.
pub fn preview(input: &str) -> Result<String, String> {
    let plan = review(input)?;
    Ok(format!(
        "{}\nBackup: {}\nCurrent file SHA-256: {}\n\nLinuxCraft will not reload Hyprland. The change loads at the next login or after hyprctl reload. Until then, Hyprland may not notice other edits to this file.",
        plan.summary,
        plan.backup.display(),
        digest(&plan.before)
    ))
}

pub fn apply(input: &str) -> Result<(), String> {
    let plan = review(input)?;
    plan.write()?;
    println!(
        "Updated {}.\nBackup: {}\nRun hyprctl reload or log in again to load the change.",
        plan.path.display(),
        plan.backup.display()
    );
    Ok(())
}

fn review(input: &str) -> Result<Plan, String> {
    let preset = parse(input)?;
    // Undo works outside Hyprland, so a preset can be removed from a text console.
    if preset.is_some() {
        check_session(env::var_os("HYPRLAND_CMD"), env::var_os("HYPRLAND_CONFIG"))?;
    }
    let absolute = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let user: Vec<_> = absolute("XDG_CONFIG_HOME")
        .into_iter()
        .chain(absolute("HOME").map(|p| p.join(".config")))
        .collect();
    let system: Vec<_> = env::split_paths(&env::var_os("XDG_CONFIG_DIRS").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .chain([PathBuf::from("/etc/xdg")])
        .collect();
    match preset {
        Some(preset) => install(preset, &user, &system),
        None => undo(&user),
    }
}

// None means undo.
fn parse(input: &str) -> Result<Option<&'static Preset>, String> {
    let name = input.trim();
    if name == "undo" {
        return Ok(None);
    }
    PRESETS
        .iter()
        .find(|p| p.name == name)
        .map(Some)
        .ok_or_else(|| {
            let list: String = PRESETS
                .iter()
                .map(|p| format!("\n  {}: {}", p.name, p.detail))
                .collect();
            format!("Enter one preset name:{list}\n  undo: remove the installed preset")
        })
}

// Hyprland exports its command line to programs it starts. They also inherit HYPRLAND_CONFIG.
fn check_session(command: Option<OsString>, config: Option<OsString>) -> Result<(), String> {
    let command = command
        .and_then(|c| c.into_string().ok())
        .ok_or("Cannot confirm which config Hyprland uses. Run LinuxCraft inside Hyprland.")?;
    let custom = |w: &str| w == "-c" || w.starts_with("--config") || w == "--safe-mode";
    if config.is_some() || command.split_whitespace().any(custom) {
        return Err(
            "Hyprland uses a custom config or safe mode. LinuxCraft edits only the default config."
                .into(),
        );
    }
    Ok(())
}

fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text))
}

impl Syntax {
    fn file(self) -> &'static str {
        match self {
            Self::Lua => "hyprland.lua",
            Self::Legacy => "hyprland.conf",
        }
    }

    fn comment(self) -> &'static str {
        match self {
            Self::Lua => "--",
            Self::Legacy => "#",
        }
    }

    fn line(self, key: &str, value: &str) -> String {
        let mut value = value.to_owned();
        if key.contains(":col.") {
            let (colors, angle): (Vec<_>, Vec<_>) =
                value.split(' ').partition(|word| word.len() == 8);
            let angle = angle.first().unwrap_or(&"0");
            value = match self {
                Self::Lua => {
                    let colors: Vec<_> = colors.iter().map(|c| format!(r#""rgba({c})""#)).collect();
                    format!("{{colors={{{}}},angle={angle}}}", colors.join(","))
                }
                Self::Legacy => {
                    let colors: String = colors.iter().map(|c| format!("rgba({c}) ")).collect();
                    format!("{colors}{angle}deg")
                }
            };
        }
        match self {
            Self::Lua => format!("hl.config({{[\"{}\"]={value}}})\n", key.replace(':', ".")),
            Self::Legacy => format!("{key} = {value}\n"),
        }
    }

    // The checksum shows whether a block was edited, even if a later version changes the preset.
    fn block(self, preset: &Preset) -> String {
        let (name, mark) = (preset.name, self.comment());
        let body: String = KEYS
            .iter()
            .zip(preset.values)
            .map(|(key, value)| self.line(key, value))
            .collect();
        let sum = &digest(&body)[..16];
        format!("{mark} {BEGIN} {name} {sum}\n{body}{mark} {END}\n")
    }

    // Return the text without our block, and the block if there is one.
    fn split(self, text: &str) -> Result<(String, Option<String>), String> {
        if !marked(text) {
            return Ok((text.into(), None));
        }
        self.split_block(text)
            .map(|(rest, block)| (rest, Some(block)))
            .ok_or_else(|| {
                format!(
                    "The LinuxCraft preset block in {} was edited. Remove it by hand and try again.",
                    self.file()
                )
            })
    }

    fn split_block(self, text: &str) -> Option<(String, String)> {
        let mark = self.comment();
        let (before, tail) = text.split_once(&format!("{mark} {BEGIN} "))?;
        let (header, tail) = tail.split_once('\n')?;
        let (body, after) = tail.split_once(&format!("{mark} {END}"))?;
        // An editor may have dropped the last newline of the file.
        let after = if after.is_empty() {
            after
        } else {
            after.strip_prefix('\n')?
        };
        let (name, sum) = header.split_once(' ')?;
        if !(before.is_empty() || before.ends_with('\n'))
            || !name.bytes().all(|b| b.is_ascii_lowercase())
            || digest(body)[..16] != *sum
            || [before, body, after].into_iter().any(marked)
        {
            return None;
        }
        // Installing adds one newline before the block, even after a final newline.
        let mut rest = before.strip_suffix('\n').unwrap_or(before).to_owned();
        if !after.is_empty() && !rest.is_empty() && !rest.ends_with('\n') {
            rest.push('\n');
        }
        rest.push_str(after);
        let block = format!("{mark} {BEGIN} {header}\n{body}{mark} {END}\n");
        Some((rest, block))
    }

    // None means that a line added at the end might not run at the top level.
    fn check_end(self, text: &str) -> Option<()> {
        match self {
            Self::Lua => check_lua(text),
            Self::Legacy => check_legacy(text),
        }
    }
}

fn marked(text: &str) -> bool {
    text.contains(BEGIN) || text.contains(END)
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

// These two checks follow the same rules as gui::hyprsave.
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
            let length = tail.bytes().take_while(|b| word_byte(b)).count();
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

fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

// Hyprland looks for hyprland.lua everywhere before older versions fall back to hyprland.conf.
fn locate(user: &[PathBuf], system: &[PathBuf]) -> Result<(Syntax, PathBuf), String> {
    let find = |dirs: &[PathBuf], syntax: Syntax| {
        dirs.iter()
            .map(|dir| dir.join("hypr").join(syntax.file()))
            .find(|path| exists(path))
    };
    if let Some(path) = find(user, Syntax::Lua) {
        return Ok((Syntax::Lua, path));
    }
    if let Some(path) = find(system, Syntax::Lua) {
        return Err(format!(
            "Hyprland loads {}. Copy it to your Hyprland config folder first.",
            path.display()
        ));
    }
    find(user, Syntax::Legacy)
        .map(|path| (Syntax::Legacy, path))
        .ok_or_else(|| {
            "No Hyprland config found. Start Hyprland once to create the default one.".into()
        })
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
    if meta.permissions().readonly() || meta.len() > MAX_BYTES as u64 {
        return Err(format!("{} is read-only or too large.", path.display()));
    }
    String::from_utf8(fs::read(path).map_err(failed)?)
        .map_err(|_| format!("{} is not valid UTF-8.", path.display()))
}

// Numbers keep the preview stable, unlike a timestamp.
fn free_backup(path: &Path) -> Result<PathBuf, String> {
    (1..1000)
        .map(|n| {
            let mut name = path.as_os_str().to_owned();
            name.push(format!(".linuxcraft-preset-{n}.bak"));
            PathBuf::from(name)
        })
        .find(|backup| !exists(backup))
        .ok_or_else(|| format!("Too many preset backups beside {}.", path.display()))
}

fn install(preset: &Preset, user: &[PathBuf], system: &[PathBuf]) -> Result<Plan, String> {
    let (syntax, path) = locate(user, system)?;
    let before = load(&path)?;
    let (rest, old) = syntax.split(&before)?;
    syntax.check_end(&rest).ok_or_else(|| {
        format!(
            "Cannot safely add a preset to {}. Check it for a return statement or an unfinished block.",
            path.display()
        )
    })?;
    let block = syntax.block(preset);
    let after = format!("{rest}\n{block}");
    if after == before {
        return Err(format!("Preset {} is already installed.", preset.name));
    }
    if after.len() > MAX_BYTES {
        return Err(format!("{} is too large.", path.display()));
    }
    let replaced = old.map_or("", |_| " The current LinuxCraft preset will be removed.");
    let legacy = match syntax {
        Syntax::Lua => "",
        Syntax::Legacy => " Hyprland 0.57 and later do not read hyprland.conf.",
    };
    let summary = format!(
        "Preset {}: {}.\n\nThis block will be saved at the end of {}:\n\n{block}\nIt overrides earlier values of these options, including saved LinuxCraft changes. Your keybinds, monitors, rules and startup programs stay unchanged.{replaced}{legacy}\n",
        preset.name,
        preset.detail,
        path.display()
    );
    Ok(Plan {
        backup: free_backup(&path)?,
        path,
        before,
        after,
        summary,
    })
}

fn undo(user: &[PathBuf]) -> Result<Plan, String> {
    let mut problem = None;
    for syntax in [Syntax::Lua, Syntax::Legacy] {
        for path in user.iter().map(|dir| dir.join("hypr").join(syntax.file())) {
            if !exists(&path) {
                continue;
            }
            let before = match load(&path) {
                Ok(text) => text,
                Err(e) => {
                    problem.get_or_insert(e);
                    continue;
                }
            };
            let (after, Some(block)) = syntax.split(&before)? else {
                continue;
            };
            return Ok(Plan {
                backup: free_backup(&path)?,
                summary: format!(
                    "This preset block will be removed from {}:\n\n{block}\nThe rest of the file stays unchanged.\n",
                    path.display()
                ),
                path,
                before,
                after,
            });
        }
    }
    Err(problem.unwrap_or_else(|| "No installed LinuxCraft preset found.".into()))
}

impl Plan {
    fn write(&self) -> Result<(), String> {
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

        // As in gui::hyprsave, a hard link keeps the watched inode alive as the backup. It never
        // overwrites an existing backup.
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
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: [(Syntax, &str); 2] = [
        (Syntax::Lua, "local function f() return 1 end"),
        (Syntax::Legacy, "general {\n  gaps_in = 5\n}\n"),
    ];

    fn preset(name: &str) -> &'static Preset {
        parse(name).unwrap().unwrap()
    }

    fn config(syntax: Syntax, text: &str) -> (tempfile::TempDir, Vec<PathBuf>, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("hypr");
        fs::create_dir(&dir).unwrap();
        let path = dir.join(syntax.file());
        fs::write(&path, text).unwrap();
        let dirs = vec![root.path().to_owned()];
        (root, dirs, path)
    }

    #[test]
    fn installs_switches_and_restores_both_formats() {
        for (syntax, original) in BOTH {
            let (_root, dirs, path) = config(syntax, original);
            let read = || fs::read_to_string(&path).unwrap();
            let glass = syntax.block(preset("glass"));
            let plan = install(preset("glass"), &dirs, &[]).unwrap();
            assert_eq!(read(), original);
            assert!(!plan.backup.exists());
            assert!(plan.summary.contains(&glass));
            plan.write().unwrap();
            assert_eq!(read(), format!("{original}\n{glass}"));
            assert_eq!(fs::read_to_string(&plan.backup).unwrap(), original);
            assert!(install(preset("glass"), &dirs, &[]).is_err());

            let focus = install(preset("focus"), &dirs, &[]).unwrap();
            assert_ne!(focus.backup, plan.backup);
            focus.write().unwrap();
            let expected = format!("{original}\n{}", syntax.block(preset("focus")));
            assert_eq!(read(), expected);

            undo(&dirs).unwrap().write().unwrap();
            assert_eq!(read(), original);
            assert!(undo(&dirs).is_err());
        }
    }

    #[test]
    fn renders_known_lines() {
        let gradient = "5e9cffff 6fd3c1ff 45";
        for (syntax, key, value, line) in [
            (
                Syntax::Lua,
                KEYS[3],
                gradient,
                r#"hl.config({["general.col.active_border"]={colors={"rgba(5e9cffff)","rgba(6fd3c1ff)"},angle=45}})"#,
            ),
            (
                Syntax::Legacy,
                KEYS[3],
                gradient,
                "general:col.active_border = rgba(5e9cffff) rgba(6fd3c1ff) 45deg",
            ),
            (
                Syntax::Legacy,
                KEYS[4],
                "4a5060aa",
                "general:col.inactive_border = rgba(4a5060aa) 0deg",
            ),
            (
                Syntax::Lua,
                KEYS[8],
                "true",
                r#"hl.config({["decoration.blur.enabled"]=true})"#,
            ),
        ] {
            assert_eq!(syntax.line(key, value), format!("{line}\n"));
        }
    }

    #[test]
    fn presets_stay_within_hyprland_limits() {
        for preset in PRESETS {
            for (key, value) in KEYS.iter().zip(preset.values) {
                let max = match *key {
                    "general:col.active_border" | "general:col.inactive_border" => {
                        for word in value.split(' ') {
                            let angle = word.parse::<u16>().is_ok_and(|n| n <= 360);
                            let color =
                                word.len() == 8 && word.bytes().all(|b| b.is_ascii_hexdigit());
                            assert!(color || angle, "{}: {value}", preset.name);
                        }
                        continue;
                    }
                    key if key.ends_with(":enabled") || key.ends_with(":dim_inactive") => {
                        assert!(matches!(value, "true" | "false"), "{}: {key}", preset.name);
                        continue;
                    }
                    "decoration:active_opacity"
                    | "decoration:inactive_opacity"
                    | "decoration:dim_strength" => 1.0,
                    "decoration:blur:passes" => 10.0,
                    _ => 20.0,
                };
                let number: f64 = value.parse().unwrap();
                assert!((0.0..=max).contains(&number), "{}: {key}", preset.name);
            }
        }
    }

    #[test]
    fn accepts_only_known_names() {
        assert!(parse(" undo\n").unwrap().is_none());
        for preset in PRESETS {
            assert_eq!(parse(preset.name).unwrap().unwrap().name, preset.name);
        }
        for input in ["", "Glass", "glass focus", "glass\nfocus", "../glass"] {
            let error = parse(input).err().unwrap();
            assert!(PRESETS.iter().all(|p| error.contains(p.detail)));
        }
    }

    #[test]
    fn keeps_saved_settings_and_later_lines() {
        let saved = "# Begin LinuxCraft settings\ngeneral:gaps_in = 5\n# End LinuxCraft settings\n";
        assert!(!marked(saved));
        let block = Syntax::Legacy.block(preset("light"));
        assert!(!block.contains("LinuxCraft settings"));
        for (text, rest) in [
            (
                format!("a = 1\n\n{saved}\n{block}"),
                format!("a = 1\n\n{saved}"),
            ),
            (
                format!("a = 1\n\n{block}\n{saved}"),
                format!("a = 1\n\n{saved}"),
            ),
            (format!("a = 1\n{block}b = 2\n"), "a = 1\nb = 2\n".into()),
            (format!("a = 1\n\n{}", block.trim_end()), "a = 1\n".into()),
        ] {
            let (left, found) = Syntax::Legacy.split(&text).ok().unwrap();
            assert_eq!((left, found.as_deref()), (rest, Some(block.as_str())));
        }
    }

    #[test]
    fn refuses_edited_blocks_and_unsafe_ends() {
        let block = Syntax::Legacy.block(preset("light"));
        for broken in [
            block.replace("gaps_in = 3", "gaps_in = 4"),
            block.replace(END, "End"),
            format!("x {block}"),
            format!("{block}{block}"),
        ] {
            assert!(Syntax::Legacy.split(&broken).is_err(), "{broken}");
        }
        for (syntax, text, safe) in [
            (Syntax::Lua, "-- return\nx = 'a\\'b' y = [[ return ]]", true),
            (Syntax::Lua, "return {}", false),
            (Syntax::Lua, "if x then return end", false),
            (Syntax::Lua, "--[[ open", false),
            (Syntax::Legacy, "a {\nb = {\n}", true),
            (Syntax::Legacy, "general {\n", false),
            (Syntax::Legacy, "# hyprlang if X\na = 1", false),
            (Syntax::Legacy, "a = 1 \\\n", false),
        ] {
            let (_root, dirs, path) = config(syntax, text);
            let plan = install(preset("light"), &dirs, &[]);
            assert_eq!(plan.is_ok(), safe, "{text}");
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
    }

    #[test]
    fn picks_the_config_hyprland_loads() {
        let (_root, dirs, path) = config(Syntax::Legacy, "a = 1\n");
        let (_other, system, _path) = config(Syntax::Lua, "");
        assert!(install(preset("focus"), &dirs, &system).is_err());
        assert!(install(preset("focus"), &[], &[]).is_err());
        assert_eq!(install(preset("focus"), &dirs, &[]).unwrap().path, path);
        let lua = path.with_extension("lua");
        fs::write(&lua, "").unwrap();
        assert_eq!(install(preset("focus"), &dirs, &system).unwrap().path, lua);
    }

    #[test]
    fn leaves_changed_files_and_backups_alone() {
        let (_root, dirs, path) = config(Syntax::Legacy, "a = 1\n");
        let plan = install(preset("focus"), &dirs, &[]).unwrap();
        fs::write(&path, "a = 2\n").unwrap();
        assert!(plan.write().is_err());
        assert!(!plan.backup.exists());

        let plan = install(preset("focus"), &dirs, &[]).unwrap();
        fs::write(&plan.backup, "older").unwrap();
        assert!(plan.write().is_err());
        assert_eq!(fs::read_to_string(&plan.backup).unwrap(), "older");
        assert_eq!(fs::read_to_string(&path).unwrap(), "a = 2\n");
        let next = install(preset("focus"), &dirs, &[]).unwrap();
        assert_ne!(next.backup, plan.backup);
    }

    #[test]
    fn refuses_custom_sessions() {
        let some = |s: &str| Some(OsString::from(s));
        assert!(check_session(some("/usr/bin/Hyprland --watchdog-fd 4"), None).is_ok());
        assert!(check_session(None, None).is_err());
        assert!(check_session(some("Hyprland"), some("/tmp/a.conf")).is_err());
        assert!(check_session(some("Hyprland -c /tmp/a.conf"), None).is_err());
        assert!(check_session(some("Hyprland --safe-mode"), None).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_linked_files_and_folders() {
        use std::os::unix::fs::symlink;
        let (root, dirs, path) = config(Syntax::Legacy, "a = 1\n");
        let real = root.path().join("real.conf");
        fs::rename(&path, &real).unwrap();
        symlink(&real, &path).unwrap();
        assert!(install(preset("focus"), &dirs, &[]).is_err());
        fs::remove_file(&path).unwrap();
        fs::hard_link(&real, &path).unwrap();
        assert!(install(preset("focus"), &dirs, &[]).is_err());
        fs::remove_file(&real).unwrap();
        assert!(install(preset("focus"), &dirs, &[]).is_ok());

        let other = tempfile::tempdir().unwrap();
        symlink(root.path().join("hypr"), other.path().join("hypr")).unwrap();
        assert!(install(preset("focus"), &[other.path().to_owned()], &[]).is_err());
    }
}
