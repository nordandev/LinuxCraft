// Made by Nordan
use std::{
    env,
    ffi::OsString,
    fs,
    io::Write,
    iter::Peekable,
    path::{Path, PathBuf},
    str::Chars,
};

// Keep these different from the marks in gui/hyprsave.rs. Both blocks can share one file.
const BEGIN: &str = "-- Begin LinuxCraft rules";
const END: &str = "-- End LinuxCraft rules";
const MAX_INPUT: usize = 1024;
const MAX_BYTES: u64 = 1024 * 1024;
const USAGE: &str = "Start with window, layer or workspace, then add match.NAME=VALUE and EFFECT=VALUE. Example: window match.class=kitty float=true size=800x600";

// Every field below exists in Hyprland 0.55.0 through 0.57.2.
// Limits are never wider than those versions allow.
#[derive(Clone, Copy)]
enum Kind {
    Bool,
    Int(i64, i64),
    Float(f64, f64),
    Pair(i64),
    Opacity,
    OneOf(&'static [&'static str]),
    Words(&'static [&'static str]),
    // The second list accepts an optional percentage.
    Style(&'static [&'static str], &'static [&'static str]),
    Regex,
    Tag,
    MatchTag,
    Selector,
    Target,
    Output,
    Monitor,
    Text,
}

const CONTENT: Kind = Kind::OneOf(&["none", "photo", "video", "game"]);

fn kind(rule: &str, field: &str) -> Option<Kind> {
    use Kind::*;
    Some(match (rule, field) {
        (
            "window",
            "match.class"
            | "match.title"
            | "match.initial_class"
            | "match.initial_title"
            | "match.xdg_tag",
        )
        | ("layer", "match.namespace") => Regex,
        (
            "window",
            "match.float" | "match.xwayland" | "match.fullscreen" | "match.pin" | "match.focus"
            | "match.group" | "match.modal",
        ) => Bool,
        ("window", "match.fullscreen_state_internal" | "match.fullscreen_state_client") => {
            Int(0, 3)
        }
        ("window", "match.content" | "content") => CONTENT,
        ("window", "match.tag") => MatchTag,
        ("window" | "workspace", "match.workspace") => Selector,
        (
            "window",
            "float"
            | "tile"
            | "fullscreen"
            | "maximize"
            | "center"
            | "pseudo"
            | "no_initial_focus"
            | "pin"
            | "persistent_size"
            | "allows_input"
            | "dim_around"
            | "decorate"
            | "focus_on_activate"
            | "keep_aspect_ratio"
            | "nearest_neighbor"
            | "no_anim"
            | "no_blur"
            | "no_dim"
            | "no_focus"
            | "no_follow_mouse"
            | "no_max_size"
            | "no_shadow"
            | "no_shortcuts_inhibit"
            | "opaque"
            | "force_rgbx"
            | "sync_fullscreen"
            | "immediate"
            | "xray"
            | "render_unfocused"
            | "no_screen_share"
            | "no_vrr"
            | "stay_focused"
            | "confine_pointer",
        )
        | (
            "layer",
            "no_anim" | "blur" | "blur_popups" | "dim_around" | "xray" | "no_screen_share",
        )
        | (
            "workspace",
            "default" | "persistent" | "no_border" | "no_rounding" | "decorate" | "no_shadow",
        ) => Bool,
        ("window", "size" | "min_size" | "max_size") => Pair(1),
        ("window", "move") => Pair(0),
        ("window", "workspace") => Target,
        ("window", "monitor") => Output,
        ("window", "opacity") => Opacity,
        ("window", "tag") => Tag,
        ("window", "rounding") => Int(0, 20),
        ("window", "rounding_power") => Float(1.0, 10.0),
        ("window", "scroll_mouse" | "scroll_touchpad") => Float(0.01, 10.0),
        ("window", "no_close_for") => Int(0, 60_000),
        ("window", "idle_inhibit") => OneOf(&["none", "always", "focus", "fullscreen"]),
        ("window", "suppress_event") => Words(&[
            "fullscreen",
            "maximize",
            "activate",
            "activatefocus",
            "fullscreenoutput",
        ]),
        ("window", "animation") => Style(&["slide", "gnomed"], &["popin"]),
        ("layer", "animation") => Style(&["slide", "fade"], &["popin"]),
        ("layer", "ignore_alpha") => Float(0.0, 1.0),
        ("layer", "above_lock") => Int(0, 2),
        ("layer", "order") => Int(-1000, 1000),
        ("window" | "workspace", "border_size") => Int(0, 100),
        ("workspace", "gaps_in" | "gaps_out" | "float_gaps") => Int(0, 1000),
        ("workspace", "animation") => Style(
            &["slide", "slidevert", "fade"],
            &["slidefade", "slidefadevert"],
        ),
        ("workspace", "layout") => OneOf(&["dwindle", "master", "scrolling", "monocle"]),
        ("workspace", "monitor") => Monitor,
        ("workspace", "default_name") => Text,
        _ => return None,
    })
}

impl Kind {
    fn hint(self) -> String {
        match self {
            Self::Bool => "Use true or false.".into(),
            Self::Int(low, high) => format!("Use a whole number from {low} to {high}."),
            Self::Float(low, high) => format!("Use a number from {low} to {high}."),
            Self::Pair(low) => format!("Use two numbers from {low} to 32767, such as 800x600."),
            Self::Opacity => "Use one to three numbers from 0 to 1. Each can be followed by override.".into(),
            Self::OneOf(names) => format!("Use one of: {}.", names.join(", ")),
            Self::Words(names) => format!("Use one or more of: {}.", names.join(", ")),
            Self::Style(plain, percent) => format!(
                "Use one of: {}, {}. A percentage can follow {}.",
                plain.join(", "),
                percent.join(", "),
                percent.join(" or ")
            ),
            Self::Regex => "Use a simple RE2 pattern that matches the whole name. Escape braces. Lookaround and backreferences are not supported.".into(),
            Self::Tag => "Use a tag name with an optional + or - in front.".into(),
            Self::MatchTag => "Use a tag name with an optional * at the end.".into(),
            Self::Selector => "Use a workspace number, name:NAME, special:NAME or r[1-5], w[tv1] and f[1] filters.".into(),
            Self::Target => "Use a workspace number, name:NAME or special:NAME. A space and silent can follow it.".into(),
            Self::Output => "Use a monitor name such as DP-1. A space and silent can follow it.".into(),
            Self::Monitor => "Use a monitor name such as DP-1 or desc:DESCRIPTION.".into(),
            Self::Text => "Use text without spaces at either end.".into(),
        }
    }

    // Return the value as Lua source, or None if it is invalid.
    fn lua(self, value: &str) -> Option<String> {
        let text = |valid: bool| valid.then(|| quote(value));
        let target = value.strip_suffix(" silent").unwrap_or(value);
        match self {
            Self::Bool => matches!(value, "true" | "false").then(|| value.into()),
            Self::Int(low, high) => integer(value, low, high).map(|n| n.to_string()),
            Self::Float(low, high) => decimal(value, low, high).map(|n| n.to_string()),
            Self::Pair(low) => {
                let (x, y) = value.split_once('x')?;
                let (x, y) = (integer(x, low, 32767)?, integer(y, low, 32767)?);
                Some(format!("{{{x}, {y}}}"))
            }
            Self::Opacity => {
                let (mut count, mut number) = (0, false);
                for word in value.split(' ') {
                    if word == "override" && number {
                        number = false;
                    } else {
                        decimal(word, 0.0, 1.0)?;
                        count += 1;
                        number = true;
                    }
                }
                text(count <= 3)
            }
            Self::OneOf(names) => text(names.contains(&value)),
            Self::Words(names) => text(value.split(' ').all(|word| names.contains(&word))),
            Self::Style(plain, percent) => text(match value.split_once(' ') {
                None => plain.contains(&value) || percent.contains(&value),
                Some((name, amount)) => {
                    percent.contains(&name)
                        && amount
                            .strip_suffix('%')
                            .is_some_and(|n| integer(n, 0, 100).is_some())
                }
            }),
            Self::Regex => text(regex(value)),
            Self::Tag => text(slug(value.strip_prefix(['+', '-']).unwrap_or(value))),
            Self::MatchTag => text(slug(value.strip_suffix('*').unwrap_or(value))),
            Self::Selector => text(workspace(value) || filters(value)),
            Self::Target => text(workspace(target)),
            Self::Output => text(slug(target)),
            Self::Monitor => text(match value.strip_prefix("desc:") {
                Some(name) => !name.is_empty() && name.trim() == name,
                None => slug(value),
            }),
            Self::Text => text(value.trim() == value),
        }
    }
}

// Lua reads UTF-8 bytes as they are. The parser already rejected control characters.
fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn integer(value: &str, low: i64, high: i64) -> Option<i64> {
    let digits = value.strip_prefix('-').unwrap_or(value);
    let plain = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    let number = value.parse::<i64>().ok().filter(|_| plain)?;
    (low..=high).contains(&number).then_some(number)
}

fn decimal(value: &str, low: f64, high: f64) -> Option<f64> {
    let (whole, fraction) = value.split_once('.').unwrap_or((value, "0"));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let number = value
        .parse::<f64>()
        .ok()
        .filter(|_| digits(whole) && digits(fraction))?;
    (low..=high).contains(&number).then_some(number)
}

fn slug(value: &str) -> bool {
    value.starts_with(|c: char| c.is_alphanumeric() || c == '_')
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn workspace(value: &str) -> bool {
    let named = value
        .strip_prefix("name:")
        .or_else(|| value.strip_prefix("special:"));
    match named {
        // Hyprland rejects names that look like numbers.
        Some(name) => slug(name) && name.chars().any(char::is_alphabetic),
        None => integer(value, 1, i32::MAX.into()).is_some(),
    }
}

fn filters(value: &str) -> bool {
    let count = |s: &str, low| integer(s, low, 10_000);
    let range = |s: &str| {
        s.split_once('-')
            .and_then(|(from, to)| Some(count(from, 1)? <= count(to, 1)?))
            .unwrap_or(false)
    };
    let mut rest = value;
    while let Some((filter, tail)) = rest.split_once(']') {
        let valid = match filter.split_once('[') {
            Some(("r", body)) => range(body),
            Some(("f", body)) => matches!(body, "-1" | "0" | "1" | "2"),
            Some(("w", body)) => {
                let number = body.trim_start_matches(['t', 'f', 'p', 'g', 'v']);
                let flags = &body[..body.len() - number.len()];
                let unique = flags.chars().all(|c| flags.matches(c).count() == 1);
                unique
                    && !(flags.contains('t') && flags.contains('f'))
                    && (count(number, 0).is_some() || range(number))
            }
            _ => false,
        };
        if !valid {
            return false;
        }
        rest = tail.trim_start();
    }
    rest.is_empty()
}

// Accept a safe part of RE2. Hyprland turns a broken pattern after negative: into match everything.
fn regex(value: &str) -> bool {
    let pattern = value.strip_prefix("negative:").unwrap_or(value);
    let pattern = pattern.strip_prefix("(?i)").unwrap_or(pattern);
    let mut chars = pattern.chars().peekable();
    let (mut depth, mut repeatable) = (0_usize, false);
    while let Some(c) = chars.next() {
        repeatable = match c {
            '\\' if chars.next_if(|c| matches!(c, 'b' | 'B')).is_some() => false,
            '\\' if escape(&mut chars).is_some() => true,
            '[' if class(&mut chars) => true,
            '(' => {
                if chars.next_if_eq(&'?').is_some() && chars.next() != Some(':') {
                    return false;
                }
                depth += 1;
                false
            }
            ')' if depth > 0 => {
                depth -= 1;
                true
            }
            '*' | '+' | '?' if repeatable => {
                chars.next_if_eq(&'?');
                false
            }
            '\\' | '[' | ')' | '*' | '+' | '?' | '{' | '}' => return false,
            '|' | '^' | '$' => false,
            _ => true,
        };
    }
    depth == 0 && !pattern.is_empty()
}

// The inner None is a shorthand such as \d, which cannot start or end a range.
fn escape(chars: &mut Peekable<Chars>) -> Option<Option<char>> {
    match chars.next()? {
        'd' | 'D' | 's' | 'S' | 'w' | 'W' => Some(None),
        c if c.is_ascii_punctuation() && c != '_' => Some(Some(c)),
        _ => None,
    }
}

fn class(chars: &mut Peekable<Chars>) -> bool {
    let item = |chars: &mut Peekable<Chars>| match chars.next()? {
        '[' => None,
        '\\' => escape(chars),
        c => Some(Some(c)),
    };
    chars.next_if_eq(&'^');
    let mut first = true;
    loop {
        if !first && chars.next_if_eq(&']').is_some() {
            return true;
        }
        first = false;
        let Some(low) = item(chars) else {
            return false;
        };
        if chars.next_if_eq(&'-').is_some() && chars.peek() != Some(&']') {
            match (low, item(chars)) {
                (Some(low), Some(Some(high))) if low <= high => (),
                _ => return false,
            }
        }
    }
}

fn fields(mut rest: &str) -> Result<Vec<(&str, &str)>, String> {
    let mut fields: Vec<(&str, &str)> = Vec::new();
    while !rest.is_empty() {
        let (key, tail) = rest.split_once('=').ok_or(USAGE)?;
        let (value, tail) = if let Some(quoted) = tail.strip_prefix('"') {
            let (value, tail) = quoted
                .split_once('"')
                .ok_or_else(|| format!("Close the quote after {key}=."))?;
            if !tail.is_empty() && !tail.starts_with(' ') {
                return Err(format!("Add a space after the value of {key}."));
            }
            (value, tail)
        } else {
            tail.split_at(tail.find(' ').unwrap_or(tail.len()))
        };
        if value.is_empty() || value.contains('"') {
            return Err(format!(
                "Enter a value for {key}. Put values with spaces inside double quotes."
            ));
        }
        if fields.iter().any(|(other, _)| *other == key) {
            return Err(format!("{key} is set twice."));
        }
        fields.push((key, value));
        rest = tail.trim_start_matches(' ');
    }
    Ok(fields)
}

// Turn the input into one line of Lua.
fn parse(input: &str) -> Result<String, String> {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    if input.len() > MAX_INPUT || input.chars().any(hidden) {
        return Err(format!(
            "Enter one line of up to {MAX_INPUT} bytes without hidden characters."
        ));
    }
    let (rule, rest) = input.trim_matches(' ').split_once(' ').ok_or(USAGE)?;
    if !matches!(rule, "window" | "layer" | "workspace") {
        return Err(USAGE.into());
    }
    let fields = fields(rest.trim_start_matches(' '))?;
    let (mut matches, mut effects) = (Vec::new(), Vec::new());
    for (key, value) in &fields {
        let kind =
            kind(rule, key).ok_or_else(|| format!("Unknown field for a {rule} rule: {key}."))?;
        let lua = kind
            .lua(value)
            .ok_or_else(|| format!("Invalid value for {key}. {}", kind.hint()))?;
        match key.strip_prefix("match.") {
            Some(name) => matches.push(format!("{name} = {lua}")),
            None => effects.push(format!("{key} = {lua}")),
        }
    }
    if matches.is_empty() || effects.is_empty() {
        return Err(format!("Add at least one match and one effect. {USAGE}"));
    }
    let on = |key| fields.contains(&(key, "true"));
    for (a, b) in [("float", "tile"), ("fullscreen", "maximize")] {
        if on(a) && on(b) {
            return Err(format!("{a} and {b} cannot both be true."));
        }
    }
    if on("default") && !fields.iter().any(|(key, _)| *key == "monitor") {
        return Err("default=true also needs monitor=NAME.".into());
    }
    let (matches, effects) = (matches.join(", "), effects.join(", "));
    Ok(if rule == "workspace" {
        format!("hl.workspace_rule({{ {matches}, {effects} }})")
    } else {
        format!("hl.{rule}_rule({{ match = {{ {matches} }}, {effects} }})")
    })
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

// None means that a line added after this text might not run at the top level.
fn check_lua(text: &str) -> Option<()> {
    let word_byte = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_' || *b >= 0x80;
    let bytes = text.as_bytes();
    // Lua skips a first line that starts with a hash.
    let mut i = if text.starts_with('#') {
        text.find('\n').unwrap_or(text.len())
    } else {
        0
    };
    // Expected closers. True marks a function, where return is harmless.
    let mut open: Vec<(&str, bool)> = Vec::new();
    while let Some(byte) = bytes.get(i) {
        let tail = text.get(i..)?;
        if let Some(comment) = tail.strip_prefix("--") {
            i += 2 + match long_bracket(comment) {
                Some(length) => length?,
                None => comment.find('\n').unwrap_or(comment.len()),
            };
            continue;
        }
        if let Some(length) = long_bracket(tail) {
            i += length?;
            continue;
        }
        if matches!(byte, b'"' | b'\'') {
            i += 1;
            while bytes.get(i)? != byte {
                i += if bytes[i] == b'\\' { 2 } else { 1 };
            }
            i += 1;
            continue;
        }
        let length = tail.bytes().take_while(word_byte).count().max(1);
        let token = &tail[..length];
        match token {
            "function" => open.push(("end", true)),
            "if" | "do" => open.push(("end", false)),
            "repeat" => open.push(("until", false)),
            "(" => open.push((")", false)),
            "{" => open.push(("}", false)),
            "[" => open.push(("]", false)),
            "end" | "until" | ")" | "}" | "]" => {
                let (closer, _) = open.pop()?;
                if closer != token {
                    return None;
                }
            }
            "return" if !open.iter().any(|(_, function)| *function) => return None,
            _ => (),
        }
        i += length;
    }
    open.is_empty().then_some(())
}

// Add the rule at the end of the LinuxCraft block. Everything else stays unchanged.
fn insert(text: &str, rule: &str) -> Result<String, String> {
    if text.lines().any(|line| line.trim() == rule) {
        return Err("This rule is already saved.".into());
    }
    let marked = |s: &str| s.contains(BEGIN) || s.contains(END);
    let (head, body, rest) = if marked(text) {
        let whole = |s: &str| s.is_empty() || s.ends_with('\n');
        text.split_once(&format!("{BEGIN}\n"))
            .and_then(|(head, tail)| {
                let (body, rest) = tail.split_once(&format!("{END}\n"))?;
                Some((head.to_owned(), body, rest))
            })
            .filter(|(head, body, rest)| {
                whole(head) && whole(body) && ![head.as_str(), *body, *rest].into_iter().any(marked)
            })
            .ok_or("The marks around the LinuxCraft rules were edited. Restore or remove them.")?
    } else {
        (format!("{text}\n"), "", "")
    };
    let before = format!("{head}{BEGIN}\n{body}");
    check_lua(&before).ok_or("Cannot safely add a rule. Check hyprland.lua for a return statement or an unfinished block.")?;
    Ok(format!("{before}{rule}\n{END}\n{rest}"))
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

fn locate(dirs: &[PathBuf]) -> Result<PathBuf, String> {
    let find = |name: &str| {
        dirs.iter()
            .map(|dir| dir.join("hypr").join(name))
            .find(|path| fs::symlink_metadata(path).is_ok())
    };
    find("hyprland.lua").ok_or_else(|| match find("hyprland.conf") {
        Some(path) => format!(
            "Found only {}. Rules need hyprland.lua, and Hyprland 0.57 no longer reads hyprland.conf.",
            path.display()
        ),
        None => "No hyprland.lua in your Hyprland config folder.".into(),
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
    if meta.permissions().readonly() || meta.len() > MAX_BYTES {
        return Err(format!("{} is read-only or too large.", path.display()));
    }
    String::from_utf8(fs::read(path).map_err(failed)?)
        .map_err(|_| format!("{} is not valid UTF-8.", path.display()))
}

struct Edit {
    path: PathBuf,
    backup: PathBuf,
    before: String,
    after: String,
    rule: String,
}

fn prepare(input: &str, dirs: &[PathBuf]) -> Result<Edit, String> {
    let rule = parse(input)?;
    let path = locate(dirs)?;
    let before = load(&path)?;
    let after = insert(&before, &rule)?;
    // A counter instead of a timestamp keeps repeated previews identical.
    let backup = (1..1000)
        .map(|n| path.with_file_name(format!("hyprland.lua.linuxcraft-rules-{n}.bak")))
        .find(|backup| fs::symlink_metadata(backup).is_err())
        .ok_or("Too many rule backups. Remove old hyprland.lua.linuxcraft-rules files.")?;
    Ok(Edit {
        path,
        backup,
        before,
        after,
        rule,
    })
}

impl Edit {
    fn describe(&self) -> String {
        format!(
            "This rule will be added to the LinuxCraft rules in {}:\n\n{}\n\nBackup: {}\n\nLater matching rules can override it. The syntax is for Hyprland 0.55 to 0.57. LinuxCraft will not reload Hyprland. The rule loads at the next login or after hyprctl reload. Then check hyprctl configerrors.",
            self.path.display(),
            self.rule,
            self.backup.display()
        )
    }

    fn save(&self) -> Result<(), String> {
        let failed = |e: std::io::Error| format!("Cannot save {}. {e}", self.path.display());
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
            return Err(format!(
                "{} changed during the save. Nothing was saved. Review the rule again.",
                self.path.display()
            ));
        }
        if let Err(e) = file.persist(&self.path) {
            let _ = fs::remove_file(&self.backup);
            return Err(failed(e.error));
        }
        Ok(())
    }
}

fn current(input: &str) -> Result<Edit, String> {
    check_session(env::var_os("HYPRLAND_CMD"), env::var_os("HYPRLAND_CONFIG"))?;
    let folder = |name: &str| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let dirs: Vec<_> = folder("XDG_CONFIG_HOME")
        .into_iter()
        .chain(folder("HOME").map(|home| home.join(".config")))
        .collect();
    prepare(input, &dirs)
}

/// Describe the exact change without writing anything.
pub fn preview(input: &str) -> Result<String, String> {
    current(input).map(|edit| edit.describe())
}

/// Save the rule. The caller shows the preview and asks for confirmation first.
pub fn apply(input: &str) -> Result<(), String> {
    current(input)?.save()
}

#[cfg(test)]
mod tests {
    use super::*;

    const INPUT: &str = "window match.class=kitty float=true";
    const RULE: &str = r#"hl.window_rule({ match = { class = "kitty" }, float = true })"#;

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
    fn builds_rules() {
        for (input, rule) in [
            (INPUT, RULE),
            (
                r#"  window  match.title="^Save \[as\]$"  float=true "#,
                r#"hl.window_rule({ match = { title = "^Save \\[as\\]$" }, float = true })"#,
            ),
            (
                r#"window match.class=negative:(?i)org\.kde\..* match.xwayland=false size=800x600 opacity="0.90 override 0.7" workspace="name:web silent""#,
                r#"hl.window_rule({ match = { class = "negative:(?i)org\\.kde\\..*", xwayland = false }, size = {800, 600}, opacity = "0.90 override 0.7", workspace = "name:web silent" })"#,
            ),
            (
                r#"layer match.namespace=waybar blur=true ignore_alpha=0.50 order=-1 animation="popin 80%""#,
                r#"hl.layer_rule({ match = { namespace = "waybar" }, blur = true, ignore_alpha = 0.5, order = -1, animation = "popin 80%" })"#,
            ),
            (
                r#"workspace match.workspace="w[tv1] f[-1]" gaps_out=0 monitor="desc:Chimei Corp 0x150C" default=true layout=master"#,
                r#"hl.workspace_rule({ workspace = "w[tv1] f[-1]", gaps_out = 0, monitor = "desc:Chimei Corp 0x150C", default = true, layout = "master" })"#,
            ),
        ] {
            assert_eq!(parse(input).unwrap(), rule, "{input}");
        }
    }

    #[test]
    fn rejects_bad_input() {
        for input in [
            "",
            "window",
            "window float=true",
            "window match.class=kitty",
            "monitor match.class=kitty float=true",
            "window match.class=kitty float",
            "window match.class=kitty float=",
            "window match.class=kitty float=yes",
            "window match.class=kitty float=true float=false",
            "window match.class=kitty float=true tile=true",
            "window match.class=kitty exec=true",
            "window match.class=kitty name=x",
            "window match.namespace=bar float=true",
            "window match.class=\"kitty float=true",
            "window match.class=\"kitty\"float=true",
            "window match.class=ki\"tty float=true",
            "window match.class=kitty\nfloat=true",
            "window match.class=kit\u{202e}ty float=true",
            "window match.class=kitty size=800",
            "window match.class=kitty size=0x600",
            "window match.class=kitty rounding=21",
            "window match.class=kitty rounding=+5",
            "window match.class=kitty opacity=1.1",
            "window match.class=kitty opacity=override",
            "window match.class=kitty opacity=\"1 1 1 1\"",
            "window match.class=kitty scroll_mouse=inf",
            "window match.class=kitty workspace=0",
            "window match.class=kitty workspace=name:12",
            "window match.class=kitty tag=+",
            "layer match.namespace=bar float=true",
            "layer match.namespace=bar animation=\"slide 80%\"",
            "workspace match.workspace=1 on_created_empty=kitty",
            "workspace match.workspace=1 default=true",
            "workspace match.workspace=r[5-1] gaps_in=0",
            "workspace match.workspace=w[tf1] gaps_in=0",
            "workspace match.workspace=w[tt1] gaps_in=0",
            "workspace match.workspace=x[1] gaps_in=0",
            "workspace match.workspace=web gaps_in=0",
        ] {
            assert!(parse(input).is_err(), "{input}");
        }
        let long = format!("window match.class={} float=true", "a".repeat(MAX_INPUT));
        assert!(parse(&long).is_err());
    }

    #[test]
    fn checks_patterns() {
        for pattern in [
            "kitty",
            "negative:kitty",
            r"^(foot|kitty)$",
            r"(?i)steam_app_\d+",
            "(?:a|b)*?",
            r"[^]a-z\w-]+",
            r"Zażółć \{1\}",
        ] {
            assert!(regex(pattern), "{pattern}");
        }
        for pattern in [
            "",
            "negative:",
            "(?i)",
            "(a",
            "a)",
            "[a",
            "[]",
            "[z-a]",
            r"[a-\d]",
            "*a",
            "a**",
            "(*a)",
            "a{2}",
            r"(a)\1",
            "(?=a)",
            "(?!a)",
            r"\q",
            r"a\",
            "[[:alpha:]]",
        ] {
            assert!(!regex(pattern), "{pattern}");
        }
    }

    #[test]
    fn saves_rules_in_one_block_with_backups() {
        let original = "local function f() return { 1 } end\n-- End LinuxCraft settings\n";
        let (_root, dirs, path) = config("hyprland.lua", original);
        let edit = prepare(INPUT, &dirs).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        let text = edit.describe();
        assert!(text.contains(RULE) && text.contains(&edit.backup.display().to_string()));
        assert_eq!(text, prepare(INPUT, &dirs).unwrap().describe());
        edit.save().unwrap();
        let first = format!("{original}\n{BEGIN}\n{RULE}\n{END}\n");
        assert_eq!(fs::read_to_string(&path).unwrap(), first);
        assert_eq!(fs::read_to_string(&edit.backup).unwrap(), original);
        assert!(prepare(INPUT, &dirs).is_err());

        fs::write(&path, format!("{first}return x\n")).unwrap();
        let edit = prepare("layer match.namespace=bar blur=true", &dirs).unwrap();
        edit.save().unwrap();
        let layer = r#"hl.layer_rule({ match = { namespace = "bar" }, blur = true })"#;
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            format!("{original}\n{BEGIN}\n{RULE}\n{layer}\n{END}\nreturn x\n")
        );
        assert!(edit.backup.ends_with("hyprland.lua.linuxcraft-rules-2.bak"));
    }

    #[test]
    fn refuses_unsafe_files() {
        for text in [
            "return {}",
            "if x then",
            "f({",
            "f(}",
            "--[[ open",
            "x = 'open",
            "-- Begin LinuxCraft rules\n",
            "-- End LinuxCraft rules\n-- Begin LinuxCraft rules\n",
            "  -- Begin LinuxCraft rules\n-- End LinuxCraft rules\n",
        ] {
            assert!(insert(text, RULE).is_err(), "{text}");
        }
        for text in [
            "",
            "#!lua\n-- return\nx = \"return\" y = [[ return ]]",
            "for i = 1, 2 do f(function() return i end) end",
            "--[==[ if ]] ]==]\nif é then x = a[b[1]] .. 'a\\'b' end",
            "repeat x() until y",
        ] {
            assert!(insert(text, RULE).is_ok(), "{text}");
        }

        let (_root, dirs, path) = config("hyprland.conf", "");
        assert!(prepare(INPUT, &dirs).err().unwrap().contains("0.57"));
        fs::remove_file(path).unwrap();
        assert!(prepare(INPUT, &dirs).is_err());
    }

    #[test]
    fn leaves_changed_files_and_backups_alone() {
        let (_root, dirs, path) = config("hyprland.lua", "a = 1\n");
        let edit = prepare(INPUT, &dirs).unwrap();
        fs::write(&path, "a = 2\n").unwrap();
        assert!(edit.save().is_err());
        assert!(!edit.backup.exists());

        let edit = prepare(INPUT, &dirs).unwrap();
        fs::write(&edit.backup, "older").unwrap();
        assert!(edit.save().is_err());
        assert_eq!(fs::read_to_string(&edit.backup).unwrap(), "older");
        assert_eq!(fs::read_to_string(&path).unwrap(), "a = 2\n");
    }

    #[test]
    fn requires_the_default_config() {
        let some = |s: &str| Some(OsString::from(s));
        assert!(check_session(some("/usr/bin/Hyprland --watchdog-fd 4"), None).is_ok());
        assert!(check_session(None, None).is_err());
        assert!(check_session(some("Hyprland"), some("/tmp/a.lua")).is_err());
        assert!(check_session(some("Hyprland -c /tmp/a.lua"), None).is_err());
        assert!(check_session(some("Hyprland --safe-mode"), None).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_linked_files() {
        let (root, dirs, path) = config("hyprland.lua", "");
        let real = root.path().join("real.lua");
        fs::rename(&path, &real).unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        assert!(prepare(INPUT, &dirs).is_err());
        fs::remove_file(&path).unwrap();
        fs::hard_link(&real, &path).unwrap();
        assert!(prepare(INPUT, &dirs).is_err());
    }
}
