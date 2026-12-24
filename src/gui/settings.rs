// Made by Nordan
use super::{Id, Item, Mode, Step};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs, io, process::Command, time::SystemTime};

pub(super) const GUIDE: &str = "Find a task\nPress Ctrl+K and type a name. Esc clears the search.\n\nInstall apps\nChoose packages in Applications. Press Ctrl+Enter to review the commands. You can cancel before installation.\n\nAdjust the desktop\nSwitches apply immediately. LinuxCraft checks the saved value. Select the switch again to undo the change. Open launches a separate settings panel.\n\nCheck your system\nOpen Diagnostics and choose Health check. Review logs before sharing them.\n\nNavigate\nTab and Shift+Tab move between controls. Page Up and Page Down scroll the list. Ctrl+Q closes LinuxCraft.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Appearance {
    System,
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Updates {
    Off,
    Notify,
    #[default]
    Install,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Accent {
    pub hue: u16,
    pub saturation: u8,
}

impl Default for Accent {
    fn default() -> Self {
        Self {
            hue: 34,
            saturation: 68,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    Theme(Appearance),
    DefaultAccent,
    CancelAccent,
    SaveAccent,
    Update(Updates),
    Interval(u16),
    AfterKernel,
    CheckTweaks,
    CheckUpdates,
    Install,
    Guide,
    History,
    Tray,
    BackgroundUpdates,
    Tips,
    Support,
    Website,
    QuickTheme,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Preferences {
    pub appearance: Appearance,
    pub accent: Accent,
    pub updates: Updates,
    pub days: u16,
    pub after_kernel: bool,
    pub tips: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotate_logo: Option<bool>,
    pub history: bool,
    pub tray: bool,
    pub checked: u64,
    pub kernel: String,
    pub tracked: BTreeMap<String, bool>,
}

pub(super) fn data_dir() -> io::Result<PathBuf> {
    base("XDG_DATA_HOME", ".local/share")
}

fn base(var: &str, fallback: &str) -> io::Result<PathBuf> {
    let path = |key| {
        env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    path(var)
        .or_else(|| path("HOME").map(|p| p.join(fallback)))
        .map(|p| p.join("linuxcraft"))
        .ok_or_else(|| io::Error::other("No user folder is available."))
}

pub(super) fn config_path() -> io::Result<PathBuf> {
    Ok(base("XDG_CONFIG_HOME", ".config")?.join("settings.json"))
}

pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn key(step: &Step, id: &str) -> String {
    format!("{}/{}", step.program, id)
}

impl Preferences {
    pub fn read(path: &Path) -> io::Result<Self> {
        match fs::read(path) {
            Ok(data) => serde_json::from_slice(&data).map_err(io::Error::other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let dir = path
            .parent()
            .ok_or_else(|| io::Error::other("No settings directory."))?;
        fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut file, self)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    }

    pub fn record(&mut self, step: &Step, id: Id) -> bool {
        if step.mode != Mode::Tweak || step.program == "hyprctl" {
            return false;
        }
        let Some(value) = step.args.last().and_then(|v| v.parse::<bool>().ok()) else {
            return false;
        };
        self.tracked.insert(key(step, id), value);
        true
    }

    pub fn due(&self, kernel: &str, time: u64) -> bool {
        !self.tracked.is_empty()
            && ((self.days != 0
                && time.saturating_sub(self.checked) >= u64::from(self.days) * 86400)
                || (self.after_kernel && !kernel.is_empty() && self.kernel != kernel))
    }

    pub fn compare(&self, items: &[Item]) -> (usize, Vec<Id>) {
        let mut count = 0;
        let mut changed = Vec::new();
        for item in items.iter().filter(|i| i.step.mode == Mode::Tweak) {
            if let Some(expected) = self.tracked.get(&key(&item.step, item.id))
                && let Some(next) = item.step.args.last().and_then(|s| s.parse::<bool>().ok())
            {
                count += 1;
                // The command sets the inverse of the live value.
                if *expected == next {
                    changed.push(item.title);
                }
            }
        }
        (count, changed)
    }
}

pub(super) fn desktop_motion(desktop: &str, items: &[Item]) -> bool {
    if let Some(enabled) = items
        .iter()
        .find(|i| i.id == "animations")
        .and_then(Item::switch_state)
    {
        return enabled;
    }
    if desktop.to_lowercase().contains("kde")
        && let Ok(config) = base("XDG_CONFIG_HOME", ".config")
        && let Some(root) = config.parent()
        && let Ok(contents) = fs::read_to_string(root.join("kdeglobals"))
    {
        return !contents.lines().any(|line| {
            line.strip_prefix("AnimationDurationFactor=")
                .is_some_and(|value| value.trim().parse::<f32>() == Ok(0.))
        });
    }
    true
}

pub(super) fn system_light() -> bool {
    if let Ok(result) = Command::new("kreadconfig6")
        .args([
            "--file",
            "kdeglobals",
            "--group",
            "Colors:Window",
            "--key",
            "BackgroundNormal",
        ])
        .output()
        && result.status.success()
    {
        let value = String::from_utf8_lossy(&result.stdout);
        let rgb: Vec<_> = value
            .trim()
            .split(',')
            .filter_map(|s| s.parse::<u8>().ok().map(u32::from))
            .collect();
        if let [r, g, b, ..] = rgb.as_slice() {
            return 299 * r + 587 * g + 114 * b >= 128000;
        }
    }
    Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
        .is_ok_and(|o| {
            o.status.success() && String::from_utf8_lossy(&o.stdout).contains("prefer-light")
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Page;
    #[test]
    fn saves_preferences_without_touching_invalid_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let mut prefs = Preferences::read(&file).unwrap();
        prefs.appearance = Appearance::Light;
        prefs.rotate_logo = Some(false);
        prefs.updates = Updates::Off;
        prefs.save(&file).unwrap();
        let loaded = Preferences::read(&file).unwrap();
        assert_eq!(loaded.appearance, Appearance::Light);
        assert_eq!(loaded.rotate_logo, Some(false));
        assert_eq!(loaded.updates, Updates::Off);
        fs::write(&file, b"{invalid").unwrap();
        assert!(Preferences::read(&file).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"{invalid");
    }

    #[test]
    fn tracks_only_saved_preferences_and_compares_the_live_value() {
        let mut prefs = Preferences {
            days: 7,
            checked: 50,
            kernel: "old".into(),
            ..Default::default()
        };
        let mut item = Item {
            id: "wrap",
            page: Page::Tweaks,
            group: "KWin",
            title: "Wrap",
            detail: String::new(),
            installed: false,
            step: Step {
                program: "kwriteconfig6",
                mode: Mode::Tweak,
                args: vec!["true"],
            },
        };
        assert!(prefs.record(&item.step, item.id));
        assert_eq!(prefs.compare(&[item.clone()]), (1, vec!["Wrap"]));
        item.step.args = vec!["false"];
        assert_eq!(prefs.compare(&[item.clone()]), (1, vec![]));
        item.step.program = "hyprctl";
        assert!(!prefs.record(&item.step, item.id));
        assert!(!prefs.due("new", 60));
        assert!(prefs.due("old", 50 + 7 * 86400));
        prefs.after_kernel = true;
        assert!(prefs.due("new", 60));
    }
}
