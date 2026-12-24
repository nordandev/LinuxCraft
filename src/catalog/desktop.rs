// Made by Nordan
use super::{Item, Mode, Page, Step, available};
use crate::system::System;
use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};
use std::{env, path::Path, process::Command};

type Name = &'static str;

const SAVE_DESKTOP: Name = "io.github.vikdevelop.SaveDesktop";
const DCONF_DESKTOPS: &[&str] = &["gnome", "cinnamon", "mate", "budgie", "unity", "pantheon"];
const PLASMA: &[&str] = &["kde", "plasma"];
const EDITORS: &[Name] = &["nano", "micro", "nvim", "vim", "hx", "vi"];
const MUTTER: Name = "org.gnome.mutter";
const FEATURES: Name = "experimental-features";

// Paths are relative to the configuration folder. Missing entries are skipped.
const BACKUPS: &[(&[&str], &[Name])] = &[
    (
        PLASMA,
        &[
            "kdeglobals",
            "kdedefaults",
            "kwinrc",
            "kwinrulesrc",
            "kglobalshortcutsrc",
            "kcminputrc",
            "kxkbrc",
            "plasmarc",
            "plasmashellrc",
            "plasma-org.kde.plasma.desktop-appletsrc",
            "plasmanotifyrc",
            "powerdevilrc",
            "ksmserverrc",
            "kscreenlockerrc",
            "krunnerrc",
            "dolphinrc",
            "konsolerc",
        ],
    ),
    (&["xfce"], &["xfce4", "Thunar"]),
    (&["hyprland"], &["hypr", "waybar"]),
];

// Step arguments are static. Reusing each string keeps catalog refreshes from growing memory.
fn keep(text: String) -> Name {
    static KEPT: Mutex<BTreeSet<Name>> = Mutex::new(BTreeSet::new());
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(&known) = kept.get(text.as_str()) {
        return known;
    }
    let text: Name = Box::leak(text.into_boxed_str());
    kept.insert(text);
    text
}

struct Host<'a> {
    desktop: String,
    wayland: bool,
    home: String,
    config: String,
    data: String,
    editor: String,
    hyprland_config: Option<String>,
    has: &'a dyn Fn(&str) -> bool,
    exists: &'a dyn Fn(&str) -> bool,
    read: &'a dyn Fn(&str, &[&str]) -> Option<String>,
}

impl Host<'_> {
    fn is(&self, names: &[&str]) -> bool {
        names.iter().any(|name| self.desktop.contains(name))
    }

    fn flatpak(&self, kind: &str, id: &str) -> bool {
        (self.has)("flatpak")
            && [
                format!("{}/flatpak", self.data).as_str(),
                "/var/lib/flatpak",
            ]
            .iter()
            .any(|root| (self.exists)(&format!("{root}/{kind}/{id}")))
    }
}

fn task(
    group: Name,
    id: Name,
    title: Name,
    detail: impl Into<String>,
    program: Name,
    args: Vec<Name>,
) -> Item {
    Item {
        id,
        page: Page::Tweaks,
        group,
        title,
        detail: detail.into(),
        installed: false,
        step: Step {
            mode: Mode::Interactive,
            program,
            args,
        },
    }
}

fn backups(host: &Host, items: &mut Vec<Item>) {
    let mut add = |id, title, detail: &str, program, args| {
        items.push(Item {
            page: Page::Storage,
            ..task("Backups", id, title, detail, program, args)
        });
    };
    if host.flatpak("app", SAVE_DESKTOP) {
        add(
            "save-desktop",
            "Save Desktop",
            "Save, import or sync desktop settings. Importing replaces current settings.",
            "flatpak",
            vec!["run", SAVE_DESKTOP],
        );
    }
    let dconf = format!("{}/dconf/user", host.config);
    if host.is(DCONF_DESKTOPS) && (host.has)("cp") && (host.exists)(&dconf) {
        add(
            "backup-dconf",
            "Back up desktop and app settings",
            "Copy the dconf database to ~/linuxcraft-dconf-backup. Earlier copies get a numbered suffix. The file may contain private data. To restore it, sign out and replace dconf/user in your configuration folder.",
            "cp",
            vec![
                "--preserve=mode,timestamps",
                "--backup=numbered",
                "--no-target-directory",
                keep(dconf),
                keep(format!("{}/linuxcraft-dconf-backup", host.home)),
            ],
        );
    }
    let files: Vec<Name> = BACKUPS
        .iter()
        .filter(|(desktops, _)| host.is(desktops))
        .flat_map(|(_, files)| files.iter().copied())
        .filter(|file| (host.exists)(&format!("{}/{file}", host.config)))
        .collect();
    if !files.is_empty() && (host.has)("tar") {
        // GNU tar renames an existing archive before it writes the new one.
        let mut args = vec![
            "--create",
            "--force-local",
            "--backup=numbered",
            "--file",
            keep(format!("{}/linuxcraft-desktop-settings.tar", host.home)),
            "--directory",
            keep(host.config.clone()),
        ];
        args.extend(files);
        add(
            "backup-desktop",
            "Back up desktop configuration",
            "Save configuration files to ~/linuxcraft-desktop-settings.tar. Earlier copies get a numbered suffix. The archive may contain private data. To restore it, sign out and extract it in your configuration folder.",
            "tar",
            args,
        );
    }
}

fn resets(host: &Host, items: &mut Vec<Item>) {
    let mut add = |id, title, detail: &str, program, args: &[Name]| {
        if (host.has)(program) {
            items.push(task(
                "Reset settings",
                id,
                title,
                detail,
                program,
                args.to_vec(),
            ));
        }
    };
    if host.is(PLASMA) {
        add(
            "reset-plasma",
            "Reset the Plasma layout and theme",
            "Apply Breeze and replace all panels and desktop widgets with the default layout. You need a backup to get the old layout back.",
            "plasma-apply-lookandfeel",
            &["--apply", "org.kde.breeze.desktop", "--resetLayout"],
        );
    }
    if host.is(&["gnome"]) {
        add(
            "reset-gnome-appearance",
            "Reset GNOME interface settings",
            "Restore default themes, fonts, cursor, clock and text scaling. You need a backup to get the old values back.",
            "gsettings",
            &["reset-recursively", "org.gnome.desktop.interface"],
        );
        add(
            "reset-gnome-shortcuts",
            "Reset GNOME window shortcuts",
            "Restore default window and workspace shortcuts. Custom command shortcuts stay unchanged. You need a backup to get the old values back.",
            "gsettings",
            &["reset-recursively", "org.gnome.desktop.wm.keybindings"],
        );
    }
    if host.is(&["xfce"]) {
        add(
            "reset-xfwm",
            "Reset the Xfce window manager",
            "Restore the default window theme, focus, compositor and workspace settings. Shortcuts stay unchanged. You need a backup to get the old values back.",
            "xfconf-query",
            &["-c", "xfwm4", "-p", "/", "-r", "-R"],
        );
    }
    if host.is(&["hyprland"]) {
        add(
            "reload-hyprland",
            "Discard temporary Hyprland changes",
            "Reload the saved configuration. This removes session changes made in LinuxCraft or with hyprctl.",
            "hyprctl",
            &["reload"],
        );
    }
    if host.is(DCONF_DESKTOPS) {
        add(
            "dconf-editor",
            "Reset individual app settings",
            "Find a setting in dconf Editor and restore its default. Wrong values can break apps or the desktop session.",
            "dconf-editor",
            &[],
        );
    }
    add(
        "reset-flatpak-overrides",
        "Reset global Flatpak overrides",
        "Remove all global overrides for your account, including permission limits and the GTK theme. Overrides for individual apps stay unchanged.",
        "flatpak",
        &["override", "--user", "--reset"],
    );
}

// Malformed output returns None, so an unreadable list is never replaced.
fn flags(output: &str) -> Option<Vec<&str>> {
    let list = output
        .trim()
        .trim_start_matches("@as ")
        .strip_prefix('[')?
        .strip_suffix(']')?;
    if list.trim().is_empty() {
        return Some(Vec::new());
    }
    list.split(',')
        .map(|flag| {
            flag.trim()
                .strip_prefix('\'')?
                .strip_suffix('\'')
                .filter(|name| {
                    !name.is_empty()
                        && name
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
                })
        })
        .collect()
}

fn toggled(current: &[&str], flag: &str) -> String {
    let mut next: Vec<_> = current.iter().copied().filter(|f| *f != flag).collect();
    if next.len() == current.len() {
        next.push(flag);
    }
    let quoted: Vec<_> = next.iter().map(|f| format!("'{f}'")).collect();
    format!("[{}]", quoted.join(", "))
}

fn displays(host: &Host, items: &mut Vec<Item>) {
    if !host.is(&["gnome"]) || !host.wayland || !(host.has)("gsettings") {
        return;
    }
    let read = |action| (host.read)("gsettings", &[action, MUTTER, FEATURES]);
    let (Some(range), Some(value)) = (read("range"), read("get")) else {
        return;
    };
    let Some(current) = flags(&value) else {
        return;
    };
    let supports = |flag: &str| range.lines().any(|line| line.trim() == format!("'{flag}'"));
    // Mutter 50 dropped the VRR flag and ignores the scaling flag that remains in its schema.
    let ignored = supports("xwayland-native-scaling") && !supports("variable-refresh-rate");
    for (flag, id, on, off, detail) in [
        (
            "scale-monitor-framebuffer",
            "mutter-scaling",
            "Turn on fractional scaling",
            "Turn off fractional scaling",
            "Then choose a scale in Displays. X11 apps may look blurry.",
        ),
        (
            "variable-refresh-rate",
            "mutter-vrr",
            "Turn on variable refresh rate options",
            "Turn off variable refresh rate options",
            "Sign in again, then check Displays. The monitor, GPU and driver must support VRR. Some monitors flicker.",
        ),
    ] {
        if ignored || !supports(flag) {
            continue;
        }
        items.push(task(
            "Experimental GNOME displays",
            id,
            if current.contains(&flag) { off } else { on },
            format!("{detail} Change one experimental option per run."),
            "gsettings",
            vec!["set", MUTTER, FEATURES, keep(toggled(&current, flag))],
        ));
    }
}

fn flatpak_themes(host: &Host, items: &mut Vec<Item>) {
    if !(host.has)("flatpak") {
        return;
    }
    let mut add = |id, title, detail: String, args| {
        items.push(task(
            "Flatpak appearance",
            id,
            title,
            detail,
            "flatpak",
            args,
        ));
    };
    let theme = (host.has)("gsettings")
        .then(|| {
            (host.read)(
                "gsettings",
                &["get", "org.gnome.desktop.interface", "gtk-theme"],
            )
        })
        .flatten()
        .map(|name| name.trim().trim_matches('\'').to_owned())
        .filter(|name| {
            name.starts_with(|c: char| c.is_ascii_alphabetic())
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
                && !name.starts_with("Adwaita")
                && !name.starts_with("HighContrast")
        });
    if let Some(theme) = theme {
        let id = format!("org.gtk.Gtk3theme.{theme}");
        if !host.flatpak("runtime", &id) {
            add(
                "flatpak-host-theme",
                "Match the desktop GTK theme",
                format!(
                    "Install the {theme} theme for GTK 3 Flatpak apps if a configured remote provides it. Flatpak selects it automatically."
                ),
                vec!["install", keep(id)],
            );
        }
    }
    let risk = "Set GTK_THEME for all Flatpak apps in your account. Libadwaita apps may look broken. Restart open apps.";
    add(
        "flatpak-theme-light",
        "Force light Adwaita in Flatpak apps",
        risk.into(),
        vec!["override", "--user", "--env=GTK_THEME=Adwaita"],
    );
    add(
        "flatpak-theme-dark",
        "Force dark Adwaita in Flatpak apps",
        risk.into(),
        vec!["override", "--user", "--env=GTK_THEME=Adwaita:dark"],
    );
    add(
        "flatpak-theme-clear",
        "Stop forcing a GTK theme in Flatpak apps",
        "Unset GTK_THEME for all Flatpak apps in your account. Other overrides stay unchanged. Restart open apps.".into(),
        vec!["override", "--user", "--unset-env=GTK_THEME"],
    );
}

fn hyprland(host: &Host, items: &mut Vec<Item>) {
    const GROUP: Name = "Hyprland configuration";
    if !host.is(&["hyprland"]) {
        return;
    }
    if (host.has)("hyprctl") && (host.has)("timeout") {
        for (id, title, detail, command) in [
            (
                "hypr-binds",
                "Active keybinds",
                "List every keybind registered in this session.",
                "binds",
            ),
            (
                "hypr-windows",
                "Window details for rules",
                "Read window classes, titles and workspaces. Titles may contain private data.",
                "clients",
            ),
            (
                "hypr-layers",
                "Layer names for rules",
                "Read the namespaces used by bars, launchers and notifications.",
                "layers",
            ),
            (
                "hypr-workspace-rules",
                "Workspace rules",
                "List the active workspace rules.",
                "workspacerules",
            ),
            (
                "hypr-config-errors",
                "Hyprland configuration errors",
                "Check the loaded configuration for parsing errors.",
                "configerrors",
            ),
        ] {
            // Direct hyprctl steps must return "ok". These print data, and timeout limits the wait.
            let mut item = task(
                GROUP,
                id,
                title,
                detail,
                "timeout",
                vec!["5", "hyprctl", command],
            );
            item.step.mode = Mode::Inspect;
            items.push(item);
        }
    }
    if (host.has)("hyprmod") {
        items.push(task(
            GROUP,
            "hyprmod",
            "Edit keybinds and rules in HyprMod",
            "Edit keybinds and window, layer and workspace rules. Setup changes your Hyprland configuration, so back it up first.",
            "hyprmod",
            vec![],
        ));
    }
    let folder = format!("{}/hypr", host.config);
    let config = host
        .hyprland_config
        .clone()
        .into_iter()
        .chain(["lua", "conf"].map(|kind| format!("{folder}/hyprland.{kind}")))
        .find(|path| (host.exists)(path));
    let editor = EDITORS
        .iter()
        .filter(|name| **name == host.editor)
        .chain(EDITORS)
        .find(|name| (host.has)(name));
    if let (Some(path), Some(&editor)) = (config, editor) {
        items.push(task(
            GROUP,
            "hypr-edit",
            "Edit the Hyprland configuration",
            format!(
                "Edit keybinds and rules in {path} with {editor}. Saved changes normally apply at once, and errors can disable shortcuts. Back it up first."
            ),
            editor,
            vec![keep(path)],
        ));
    }
    let example = [
        (
            "/usr/share/hypr/hyprland.lua",
            "hyprland-packaged-example.lua",
        ),
        (
            "/usr/share/hypr/hyprland.conf",
            "hyprland-packaged-example.conf",
        ),
    ]
    .into_iter()
    .find(|(source, _)| (host.exists)(source));
    if let Some((source, name)) = example
        && (host.has)("cp")
        && (host.exists)(&folder)
    {
        items.push(task(
            GROUP,
            "hypr-example",
            "Copy the packaged Hyprland example",
            format!(
                "Save it as {name} beside your configuration. Hyprland does not load this copy. Earlier copies get a numbered suffix."
            ),
            "cp",
            vec![
                "--backup=numbered",
                "--no-target-directory",
                source,
                keep(format!("{folder}/{name}")),
            ],
        ));
    }
    if (host.has)("nwg-shell-installer") {
        items.push(task(
            GROUP,
            "hypr-nwg-shell",
            "Add missing nwg-shell presets",
            "Copy missing files for Hyprland, sway, panels and GTK. Existing files stay unchanged. Added files can change how these tools look and start. The Hyprland presets do not work with a Lua configuration.",
            "nwg-shell-installer",
            vec!["-r", "-hypr"],
        ));
    }
}

fn add_with(items: &mut Vec<Item>, host: &Host) {
    backups(host, items);
    resets(host, items);
    displays(host, items);
    flatpak_themes(host, items);
    hyprland(host, items);
}

pub(super) fn add(items: &mut Vec<Item>, system: &System) {
    let path = |name: &str| {
        env::var(name)
            .ok()
            .filter(|path| Path::new(path).is_absolute())
    };
    let Some(home) = path("HOME") else {
        return;
    };
    let editor = ["VISUAL", "EDITOR"]
        .into_iter()
        .find_map(|name| env::var(name).ok().filter(|value| !value.is_empty()))
        .unwrap_or_default();
    let host = Host {
        desktop: system.desktop.to_lowercase(),
        wayland: system.session == "wayland",
        config: path("XDG_CONFIG_HOME").unwrap_or_else(|| format!("{home}/.config")),
        data: path("XDG_DATA_HOME").unwrap_or_else(|| format!("{home}/.local/share")),
        editor: editor.rsplit('/').next().unwrap_or_default().to_owned(),
        hyprland_config: path("HYPRLAND_CONFIG"),
        home,
        has: &available,
        exists: &|path| Path::new(path).exists(),
        read: &|program, args| {
            let output = Command::new(program).args(args).output().ok()?;
            output
                .status
                .success()
                .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
        },
    };
    add_with(items, &host);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &dyn Fn(&str) -> bool = &|_| true;
    const NONE: &dyn Fn(&str) -> bool = &|_| false;

    fn host<'a>(desktop: &str) -> Host<'a> {
        Host {
            desktop: desktop.to_lowercase(),
            wayland: true,
            home: "/home/me".into(),
            config: "/home/me/.config".into(),
            data: "/home/me/.local/share".into(),
            editor: String::new(),
            hyprland_config: None,
            has: ALL,
            exists: ALL,
            read: &|_, _| None,
        }
    }

    fn build(host: &Host) -> Vec<Item> {
        let mut items = Vec::new();
        add_with(&mut items, host);
        items
    }

    fn find<'a>(items: &'a [Item], id: &str) -> Option<&'a Item> {
        items.iter().find(|item| item.id == id)
    }

    fn mutter<'a>(range: &'a str, value: &'a str) -> impl Fn(&str, &[&str]) -> Option<String> + 'a {
        move |_, args| match args {
            ["range", MUTTER, FEATURES] => Some(range.into()),
            ["get", MUTTER, FEATURES] => Some(value.into()),
            _ => None,
        }
    }

    #[test]
    fn stays_empty_without_supported_software() {
        for desktop in ["KDE", "GNOME", "XFCE", "Hyprland", "Console"] {
            let host = Host {
                has: NONE,
                ..host(desktop)
            };
            assert!(build(&host).is_empty(), "{desktop}");
        }
    }

    #[test]
    fn matches_tasks_to_the_desktop() {
        for (desktop, present, absent) in [
            ("KDE", "reset-plasma", "backup-dconf"),
            ("ubuntu:GNOME", "reset-gnome-shortcuts", "backup-desktop"),
            ("XFCE", "reset-xfwm", "reset-plasma"),
            ("X-Cinnamon", "backup-dconf", "reset-gnome-appearance"),
            ("Hyprland", "hypr-edit", "dconf-editor"),
        ] {
            let items = build(&host(desktop));
            assert!(find(&items, present).is_some(), "{desktop} {present}");
            assert!(find(&items, absent).is_none(), "{desktop} {absent}");
        }
    }

    #[test]
    fn only_bounded_checks_run_without_a_terminal() {
        for desktop in ["KDE", "GNOME", "XFCE", "Hyprland"] {
            let items = build(&host(desktop));
            let mut ids = std::collections::HashSet::new();
            for item in &items {
                assert!(ids.insert(item.id), "{}", item.id);
                assert_ne!(item.page, Page::Apps);
                match item.step.mode {
                    Mode::Inspect => {
                        assert_eq!(item.step.program, "timeout");
                        assert_eq!(item.step.args[..2], ["5", "hyprctl"]);
                    }
                    Mode::Interactive => assert_ne!(item.step.program, "timeout"),
                    Mode::Tweak => panic!("{} has no readback", item.id),
                }
            }
        }
    }

    #[test]
    fn copies_keep_earlier_files() {
        for desktop in ["KDE", "GNOME", "XFCE", "Hyprland"] {
            for item in build(&host(desktop)) {
                if ["cp", "tar"].contains(&item.step.program) {
                    assert!(item.step.args.contains(&"--backup=numbered"), "{}", item.id);
                }
            }
        }
    }

    #[test]
    fn archives_only_existing_files() {
        let exists = |path: &str| path == "/home/me/.config/kwinrc";
        let host = Host {
            exists: &exists,
            ..host("KDE")
        };
        let items = build(&host);
        assert_eq!(
            find(&items, "backup-desktop").unwrap().step.args,
            [
                "--create",
                "--force-local",
                "--backup=numbered",
                "--file",
                "/home/me/linuxcraft-desktop-settings.tar",
                "--directory",
                "/home/me/.config",
                "kwinrc",
            ]
        );
        let host = Host {
            exists: NONE,
            ..host
        };
        assert!(find(&build(&host), "backup-desktop").is_none());
    }

    #[test]
    fn parses_only_well_formed_flag_lists() {
        assert_eq!(flags("@as []\n"), Some(vec![]));
        assert_eq!(flags("['a-b', 'c']"), Some(vec!["a-b", "c"]));
        for output in ["", "a", "['a'", "[a]", "['a', ]", "['a b']", "['']"] {
            assert_eq!(flags(output), None, "{output}");
        }
    }

    #[test]
    fn preserves_other_mutter_features() {
        let range = "flags\n'scale-monitor-framebuffer'\n'kms-modifiers'\n'variable-refresh-rate'\n'xwayland-native-scaling'\n";
        let read = mutter(range, "['kms-modifiers', 'variable-refresh-rate']\n");
        let host = Host {
            read: &read,
            ..host("GNOME")
        };
        let items = build(&host);
        let scaling = find(&items, "mutter-scaling").unwrap();
        assert_eq!(scaling.title, "Turn on fractional scaling");
        assert_eq!(
            scaling.step.args[3],
            "['kms-modifiers', 'variable-refresh-rate', 'scale-monitor-framebuffer']"
        );
        let vrr = find(&items, "mutter-vrr").unwrap();
        assert_eq!(vrr.title, "Turn off variable refresh rate options");
        assert_eq!(vrr.step.args[3], "['kms-modifiers']");
        assert_eq!(toggled(&["kms-modifiers"], "kms-modifiers"), "[]");

        let x11 = Host {
            wayland: false,
            ..host
        };
        assert!(find(&build(&x11), "mutter-scaling").is_none());
    }

    #[test]
    fn hides_mutter_features_without_effect() {
        for (range, value, scaling) in [
            // GNOME 45
            (
                "flags\n'scale-monitor-framebuffer'\n'kms-modifiers'\n'rt-scheduler'\n'autoclose-xwayland'\n",
                "@as []",
                true,
            ),
            // GNOME 50
            (
                "flags\n'scale-monitor-framebuffer'\n'kms-modifiers'\n'autoclose-xwayland'\n'xwayland-native-scaling'\n",
                "@as []",
                false,
            ),
            ("flags\n'scale-monitor-framebuffer'\n", "unreadable", false),
        ] {
            let read = mutter(range, value);
            let items = build(&Host {
                read: &read,
                ..host("GNOME")
            });
            assert_eq!(
                find(&items, "mutter-scaling").is_some(),
                scaling,
                "{range} {value}"
            );
            assert!(find(&items, "mutter-vrr").is_none());
        }
    }

    #[test]
    fn validates_the_host_theme() {
        for (theme, expected) in [
            ("'Yaru-dark'\n", Some("org.gtk.Gtk3theme.Yaru-dark")),
            ("'Adwaita-dark'\n", None),
            ("'My theme'\n", None),
            ("'--help'\n", None),
            ("''\n", None),
        ] {
            let read = |_: &str, args: &[&str]| {
                (args.last() == Some(&"gtk-theme")).then(|| theme.to_owned())
            };
            let items = build(&Host {
                exists: NONE,
                read: &read,
                ..host("GNOME")
            });
            let id = find(&items, "flatpak-host-theme").map(|item| item.step.args[1]);
            assert_eq!(id, expected, "{theme}");
        }
        let read = |_: &str, _: &[&str]| Some("'Yaru-dark'".to_owned());
        let items = build(&Host {
            read: &read,
            ..host("GNOME")
        });
        assert!(find(&items, "flatpak-host-theme").is_none());
    }

    #[test]
    fn opens_the_active_hyprland_configuration() {
        let conf = |path: &str| path.ends_with("/hypr/hyprland.conf");
        for (editor, custom, exists, expected) in [
            (
                "vim",
                None,
                ALL,
                ("vim", "/home/me/.config/hypr/hyprland.lua"),
            ),
            (
                "rm",
                None,
                &conf as &dyn Fn(&str) -> bool,
                ("nano", "/home/me/.config/hypr/hyprland.conf"),
            ),
            (
                "",
                Some("/home/me/my.lua".to_owned()),
                ALL,
                ("nano", "/home/me/my.lua"),
            ),
        ] {
            let items = build(&Host {
                editor: editor.into(),
                hyprland_config: custom,
                exists,
                ..host("Hyprland")
            });
            let step = &find(&items, "hypr-edit").unwrap().step;
            assert_eq!((step.program, step.args[0]), expected);
        }
        let items = build(&Host {
            exists: NONE,
            ..host("Hyprland")
        });
        assert!(find(&items, "hypr-edit").is_none());
        assert!(find(&items, "hypr-example").is_none());
    }

    #[test]
    fn reuses_dynamic_arguments() {
        let first = keep("linuxcraft-test-argument".into());
        assert!(std::ptr::eq(first, keep("linuxcraft-test-argument".into())));
    }
}
