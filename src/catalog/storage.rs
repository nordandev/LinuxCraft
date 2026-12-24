// Made by Nordan
use super::{Item, Mode, Page, Step, System, available};
use std::{path::Path, sync::OnceLock};

type Name = &'static str;
type Browser = (Name, Name, &'static [Name], &'static [Name], Name);

const LOCALES: Name = "/usr/share/locale";

struct Folders {
    home: Name,
    launchers: Option<Name>,
}

// Steps hold static arguments. The home folder is leaked once per process.
fn folders() -> Option<&'static Folders> {
    static FOLDERS: OnceLock<Option<Folders>> = OnceLock::new();
    FOLDERS
        .get_or_init(|| {
            let home = std::env::var("HOME").ok()?;
            if !plain_path(&home) || !Path::new(&home).is_dir() {
                return None;
            }
            let launchers = format!("{}/.local/share/applications", home.trim_end_matches('/'));
            Some(Folders {
                launchers: Path::new(&launchers)
                    .is_dir()
                    .then(|| &*Box::leak(launchers.into_boxed_str())),
                home: Box::leak(home.into_boxed_str()),
            })
        })
        .as_ref()
}

// Only scan an unambiguous absolute home path below the filesystem root.
fn plain_path(path: &str) -> bool {
    path.starts_with('/')
        && path.chars().any(|c| c != '/')
        && !path.split('/').any(|part| matches!(part, "." | ".."))
        && path
            .chars()
            .all(|c| c.is_alphanumeric() || "/._-@+".contains(c))
}

// -ls escapes control characters in file names. -xdev stays on one filesystem.
fn search(roots: &[Name], tests: &[Name]) -> Vec<Name> {
    let mut args = vec!["--verbose", "60", "find"];
    args.extend(roots);
    args.extend(["-xdev", "-mindepth", "1", "-name", ".*", "-prune", "-o"]);
    args.extend(tests);
    args.push("-ls");
    args
}

// ID, title, possible commands, arguments and description.
// Chromium browsers reject chrome://settings pages from the command line.
#[rustfmt::skip]
const BROWSERS: &[Browser] = &[
    ("clear-firefox", "Clear Firefox history and cookies", &["firefox", "firefox-esr"], &["about:preferences#privacy"], FIREFOX),
    ("clear-librewolf", "Clear LibreWolf history and cookies", &["librewolf"], &["about:preferences#privacy"], FIREFOX),
    ("clear-chromium", "Clear Chromium history and cookies", &["chromium", "chromium-browser"], &[], CHROMIUM),
    ("clear-chrome", "Clear Chrome history and cookies", &["google-chrome-stable", "google-chrome"], &[], CHROMIUM),
    ("clear-brave", "Clear Brave history and cookies", &["brave", "brave-browser"], &[], CHROMIUM),
];
const FIREFOX: Name = "Open the browser's privacy settings and choose what to clear. Deleted history cannot be restored. Clearing cookies signs you out of websites.";
const CHROMIUM: Name = "Open the browser, then press Ctrl+Shift+Delete and choose what to clear. Deleted history cannot be restored. With sync on, it can also disappear from your other devices. Clearing cookies signs you out of websites.";

pub(super) fn add(items: &mut Vec<Item>, system: &System) {
    tasks(
        items,
        &system.desktop,
        folders(),
        Path::new(LOCALES).is_dir(),
        &available,
    );
}

fn tasks(
    items: &mut Vec<Item>,
    desktop: &str,
    folders: Option<&Folders>,
    locales: bool,
    has: &dyn Fn(&str) -> bool,
) {
    use Mode::{Inspect, Interactive};
    let mut add = |group, id, title, detail: &str, mode, program: Name, args: Vec<Name>| {
        if has(program) {
            items.push(Item {
                id,
                page: Page::Storage,
                group,
                title,
                detail: detail.into(),
                installed: false,
                step: Step {
                    mode,
                    program,
                    args,
                },
            });
        }
    };

    if let Some(&Folders { home, launchers }) = folders {
        if has("find") {
            let mut roots = vec![home];
            roots.extend(launchers);
            #[rustfmt::skip]
            let searches = [
                ("large-files", "Large files", "List files over 1 GiB in your home folder. Hidden folders and other filesystems are skipped. The search stops after 60 seconds.", search(&[home], &["-type", "f", "-size", "+1G"])),
                ("old-files", "Large files unchanged for a year", "List files over 100 MiB in your home folder that have not changed for a year. Hidden folders and other filesystems are skipped. The search stops after 60 seconds.", search(&[home], &["-type", "f", "-size", "+100M", "-mtime", "+365"])),
                ("broken-links", "Broken shortcuts", "List symbolic links with a missing target in your home folder and application menu. A link to an unplugged drive also counts. The search stops after 60 seconds.", search(&roots, &["-xtype", "l"])),
            ];
            for (id, title, detail, args) in searches {
                add("Files", id, title, detail, Inspect, "timeout", args);
            }
        }
        add(
            "Files",
            "browse-files",
            "Browse folder sizes",
            "Scan your home folder with ncdu, including hidden folders. File deletion and the shell are turned off for this session.",
            Interactive,
            "ncdu",
            vec!["-x", "-r", "-r", home],
        );
        add(
            "Files",
            "duplicate-files",
            "Duplicate files",
            "Compare files of at least 1 MiB in your home folder and list exact copies. Nothing is deleted. Hidden files are skipped, but mounted folders are included. Reading large folders can take hours. Press Ctrl+C to stop.",
            Interactive,
            "fdupes",
            vec!["-r", "-n", "-A", "-S", "-G", "1048576", home],
        );
    }
    if let Some(program) = ["krokiet", "czkawka_gui"].into_iter().find(|p| has(p)) {
        add(
            "Files",
            "duplicate-cleaner",
            "Review duplicates and large files",
            "Choose folders to scan in Krokiet or Czkawka. The app can delete files. Keep one copy from each group and check the paths before you confirm.",
            Interactive,
            program,
            vec![],
        );
    }

    if locales {
        add(
            "Languages",
            "language-size",
            "Translation files",
            "Measure translations installed with system packages. Deleting them by hand is not advised because package updates can restore them.",
            Inspect,
            "du",
            vec!["-sh", LOCALES],
        );
    }
    add(
        "Languages",
        "locales",
        "Installed locales",
        "List languages and regional formats available to programs.",
        Inspect,
        "locale",
        vec!["-a"],
    );

    for &(id, title, programs, args, detail) in BROWSERS {
        if let Some(program) = programs.iter().copied().find(|p| has(p)) {
            add(
                "Privacy",
                id,
                title,
                detail,
                Interactive,
                program,
                args.to_vec(),
            );
        }
    }
    add(
        "Privacy",
        "clear-traces",
        "Clear shell history and recent files",
        "Open BleachBit and select only the shells, recent documents or browsers you want to clear. Close those apps first and use Preview. Deleted data cannot be restored.",
        Interactive,
        "bleachbit",
        vec![],
    );
    add(
        "Privacy",
        "clear-kde-traces",
        "Clear KDE history",
        "Open Sweeper to clear recent documents, command history and Konqueror data. Every entry may be selected at first, so clear the ones you want to keep. Deleted data cannot be restored.",
        Interactive,
        "sweeper",
        vec![],
    );

    let desktop = desktop.to_ascii_lowercase();
    if desktop.contains("gnome") {
        add(
            "Automatic cleanup",
            "auto-cleanup-gnome",
            "File history and automatic cleanup",
            "Open GNOME Settings, then go to Privacy and File History & Trash. Clear recent files or schedule deletion of old trash and temporary files. Deleted files cannot be restored.",
            Interactive,
            "gnome-control-center",
            vec![],
        );
    } else if desktop.contains("kde") || desktop.contains("plasma") {
        add(
            "Privacy",
            "recent-files-kde",
            "Recent files in Plasma",
            "Choose which apps Plasma remembers files for or clear the activity history. Cleared history cannot be restored.",
            Interactive,
            "kcmshell6",
            vec!["kcm_recentFiles"],
        );
        add(
            "Automatic cleanup",
            "auto-trash-kde",
            "Automatic trash cleanup",
            "Set an age or size limit for the KDE trash. KDE checks the limits when you move something to the trash. Files over the age limit are permanently deleted.",
            Interactive,
            "kcmshell6",
            vec!["kcm_trash"],
        );
    }
    #[rustfmt::skip]
    let timers = [
        ("cleanup-timers", "System cleanup schedule", "Check when temporary files, package archives and Snapper snapshots are cleaned.", vec!["list-timers", "systemd-tmpfiles-clean.timer", "paccache.timer", "snapper-cleanup.timer", "--all", "--no-pager"]),
        ("user-cleanup-timers", "Personal cleanup schedule", "Check when systemd cleans temporary files for your account.", vec!["--user", "list-timers", "systemd-tmpfiles-clean.timer", "--all", "--no-pager"]),
    ];
    for (id, title, detail, args) in timers {
        add(
            "Automatic cleanup",
            id,
            title,
            detail,
            Inspect,
            "systemctl",
            args,
        );
    }

    // Keep these commands without arguments. The user picks the drive inside the app.
    add(
        "Disks",
        "erase-free-space",
        "Wipe free space in BleachBit",
        "High risk. Choose the free space task and drive inside BleachBit. This can temporarily fill the drive and interrupt writes. It cannot guarantee erasure on SSDs or snapshots.",
        Interactive,
        "bleachbit",
        vec![],
    );
    add(
        "Disks",
        "erase-disk",
        "Erase a drive",
        "Open GNOME Disks. LinuxCraft does not choose a drive or an erase option. Formatting a drive destroys all its partitions. Back up first and check the selected model and size. Overwriting can leave data on an SSD.",
        Interactive,
        "gnome-disks",
        vec![],
    );
    add(
        "Disks",
        "erase-partition",
        "Shred a partition",
        "Open KDE Partition Manager. LinuxCraft does not choose a partition. Shredding destroys its contents once you apply the pending operations. Back up first and check the selected device. Overwriting can leave data on an SSD.",
        Interactive,
        "partitionmanager",
        vec![],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{plan, preview};
    use std::collections::HashSet;

    const FOLDERS: Folders = Folders {
        home: "/home/test",
        launchers: Some("/home/test/.local/share/applications"),
    };

    fn build(desktop: &str, has: &dyn Fn(&str) -> bool) -> Vec<Item> {
        let mut items = Vec::new();
        tasks(&mut items, desktop, Some(&FOLDERS), true, has);
        items
    }

    fn line(items: &[Item], id: &str) -> String {
        preview(&plan(items, &[id]).unwrap())
    }

    #[test]
    fn only_bounded_reads_run_without_a_terminal() {
        let mut inspected = HashSet::new();
        for desktop in ["GNOME", "KDE", "XFCE"] {
            let items = build(desktop, &|_| true);
            let mut ids = HashSet::new();
            for item in &items {
                assert!(ids.insert(item.id), "{}", item.id);
                assert_eq!(item.page, Page::Storage);
                assert_ne!(item.step.mode, Mode::Tweak);
                if item.step.mode == Mode::Inspect {
                    inspected.insert(item.id);
                }
            }
        }
        assert_eq!(
            inspected,
            HashSet::from([
                "large-files",
                "old-files",
                "broken-links",
                "language-size",
                "locales",
                "cleanup-timers",
                "user-cleanup-timers",
            ])
        );
    }

    #[test]
    fn never_builds_shell_or_delete_commands() {
        for desktop in ["GNOME", "KDE"] {
            for Item { id, step, .. } in build(desktop, &|_| true) {
                assert!(
                    ![
                        "sh", "bash", "sudo", "pkexec", "rm", "shred", "dd", "wipefs"
                    ]
                    .contains(&step.program),
                    "{id}"
                );
                for arg in &step.args {
                    assert!(
                        ![
                            "-delete",
                            "-exec",
                            "-execdir",
                            "-ok",
                            "-d",
                            "--delete",
                            "-N",
                            "--clean",
                            "--shred",
                            "--automatic",
                        ]
                        .contains(arg),
                        "{id} {arg}"
                    );
                    assert!(!arg.contains("://"), "{id} {arg}");
                }
            }
        }
    }

    #[test]
    fn cleaners_open_without_a_target_or_preset() {
        let items = build("KDE", &|_| true);
        assert!(
            items
                .iter()
                .filter(|i| i.id.starts_with("erase-"))
                .all(Item::high_risk)
        );
        for id in [
            "erase-disk",
            "erase-partition",
            "erase-free-space",
            "duplicate-cleaner",
            "clear-traces",
            "clear-kde-traces",
            "clear-chromium",
        ] {
            let item = items.iter().find(|i| i.id == id).unwrap();
            assert_eq!(item.step.mode, Mode::Interactive, "{id}");
            assert!(item.step.args.is_empty(), "{id}");
        }
    }

    #[test]
    fn file_checks_skip_hidden_folders_and_other_filesystems() {
        let items = build("", &|_| true);
        assert_eq!(
            line(&items, "large-files"),
            "timeout --verbose 60 find /home/test -xdev -mindepth 1 -name '.*' -prune -o -type f -size +1G -ls"
        );
        assert_eq!(
            line(&items, "broken-links"),
            "timeout --verbose 60 find /home/test /home/test/.local/share/applications -xdev -mindepth 1 -name '.*' -prune -o -xtype l -ls"
        );
        assert_eq!(line(&items, "browse-files"), "ncdu -x -r -r /home/test");
        assert_eq!(
            line(&items, "duplicate-files"),
            "fdupes -r -n -A -S -G 1048576 /home/test"
        );
    }

    #[test]
    fn hides_missing_tools_and_uses_alternative_names() {
        assert!(build("GNOME", &|_| false).is_empty());
        assert!(build("", &|p| p == "timeout").is_empty());
        let items = build("KDE", &|p| {
            ["firefox-esr", "chromium-browser", "czkawka_gui"].contains(&p)
        });
        let programs: Vec<_> = items.iter().map(|i| i.step.program).collect();
        assert_eq!(programs, ["czkawka_gui", "firefox-esr", "chromium-browser"]);
        assert_eq!(
            line(&items, "clear-firefox"),
            "firefox-esr 'about:preferences#privacy'"
        );
    }

    #[test]
    fn desktop_panels_match_the_session() {
        let ids = |desktop| -> Vec<_> {
            build(desktop, &|p| {
                ["gnome-control-center", "kcmshell6"].contains(&p)
            })
            .iter()
            .map(|i| i.id)
            .collect()
        };
        assert_eq!(ids("ubuntu:GNOME"), ["auto-cleanup-gnome"]);
        assert_eq!(ids("KDE"), ["recent-files-kde", "auto-trash-kde"]);
        assert!(ids("XFCE").is_empty());
    }

    #[test]
    fn unusual_home_paths_disable_file_checks() {
        for path in [
            "/home/test",
            "/home/żółw",
            "/home/user@example.org",
            "/root",
        ] {
            assert!(plain_path(path), "{path}");
        }
        for path in [
            "",
            "/",
            "//",
            "home/test",
            "-delete",
            "/home/../etc",
            "/home/a b",
            "/home/a;id",
            "/home/$USER",
            "/home/a\n",
        ] {
            assert!(!plain_path(path), "{path:?}");
        }
        let mut items = Vec::new();
        tasks(&mut items, "", None, false, &|_| true);
        assert!(
            items
                .iter()
                .all(|i| i.group != "Files" || i.step.args.is_empty())
        );
        assert!(items.iter().all(|i| i.id != "language-size"));
    }
}
