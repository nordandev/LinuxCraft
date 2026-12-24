// Made by Nordan
use super::{Action, App, Choice, Detail, Message, System, tools, top};
use crate::catalog::{Page, preview_catalog};
use crate::system::Manager;
use iced::Task;

fn accent_path() -> Option<std::path::PathBuf> {
    std::env::var_os("LINUXCRAFT_PREVIEW_DIR")
        .map(std::path::PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("preview-accent.json"))
}

impl App {
    pub(super) fn save_preview_accent(&mut self) {
        if let Some(path) = accent_path()
            && let Err(error) =
                std::fs::write(path, serde_json::to_vec(&self.prefs.accent).unwrap())
        {
            self.config_error = Some(format!("Could not save the preview color. {error}"));
        }
    }

    pub(super) fn load_preview(&mut self) {
        if let Some(path) = accent_path()
            && let Ok(data) = std::fs::read(path)
            && let Ok(accent) = serde_json::from_slice(&data)
        {
            self.prefs.accent = accent;
        }
        self.system = System {
            distro: "Arch Linux".into(),
            distro_id: "arch".into(),
            user: "arch".into(),
            hostname: "archlinux".into(),
            model: "Virtual Machine".into(),
            desktop: "KDE".into(),
            session: "wayland".into(),
            kernel: "7.3.9-arch1-1".into(),
            shell: "bash".into(),
            cpu: "Intel(R) Core(TM) i5-9400F CPU @ 2.90GHz".into(),
            uptime: "3 h 5 min".into(),
            memory: Some((1_740_800, 4_915_200)),
            disk: Some((3_250_000, 41_600_000)),
            manager: Some(Manager::Pacman),
            packages: Some(
                [
                    "breeze",
                    "ttf-dejavu",
                    "firefox",
                    "dolphin",
                    "kate",
                    "git",
                    "konsole",
                ]
                .into_iter()
                .map(String::from)
                .collect(),
            ),
            repository: None,
        };
        self.items = preview_catalog(&self.system);
        self.machine.sample(&self.items);
        self.local = super::local::discover(&self.system);
        self.desktop_motion = super::smooth::windows_motion();
        self.tools = tools::parse_panels(
            "kcmshell6",
            "KDE Plasma",
            "kcm_animations - Configure animation speed and style\n\
             kcm_kwin_effects - Configure compositor settings for desktop effects\n\
             kcm_desktoppaths - Location for Personal Files\n\
             kcm_kwinscreenedges - Configure active screen edges\n\
             kcm_kwintabbox - Navigation through windows\n\
             kcm_kwin_virtualdesktops - Configure virtual desktops",
        );
    }

    // Both keyboard shortcuts and pointer events pass through this allowlist.
    pub(super) fn preview_action(&mut self, action: Action) -> Option<Task<Message>> {
        use Action::*;
        match action {
            Page(_) | Search | Collapse | RotateLogo | Filter(_) | Toggle(_) | Clear | Run(_)
            | Inspect(_) | Remove(_) | Review | Back | Copy | CopyApps | PasteApps => return None,
            Set(
                Choice::Theme(_)
                | Choice::DefaultAccent
                | Choice::CancelAccent
                | Choice::SaveAccent
                | Choice::QuickTheme
                | Choice::Tips
                | Choice::History
                | Choice::Interval(_)
                | Choice::AfterKernel
                | Choice::Update(_)
                | Choice::Guide,
            ) => return None,
            Local(entry) if entry.input.is_some() => return None,
            Local(entry) if entry.detail.starts_with("High risk") => {
                self.detail = Some(Detail::Confirm(entry, Box::new(super::local::Job::Preview)));
                self.focus = Some(Back);
                return Some(iced::widget::operation::focus("no-input"));
            }
            Open(index) if self.tools.get(index).is_some_and(tools::Tool::high_risk) => {
                self.review_tool(self.tools[index].clone());
                self.focus = Some(Back);
                return Some(iced::widget::operation::focus("no-input"));
            }
            Apply if self.warning_open() => {
                let title = match &self.detail {
                    Some(Detail::Confirm(entry, _)) => entry.title,
                    Some(Detail::Review(review)) => review.title,
                    _ => return Some(Task::none()),
                };
                if matches!(self.detail, Some(Detail::Review(_))) {
                    self.simulate_review();
                }
                self.detail = None;
                return Some(self.notify(title, Ok("Preview only. No command was run.".into())));
            }
            Refresh => return Some(Task::none()),
            Set(Choice::BackgroundUpdates) => {
                self.background_updates = !self.background_updates;
                return Some(Task::none());
            }
            Apply if matches!(self.detail, Some(Detail::Review(_))) => self.simulate_review(),
            Apply
                if let Some(Detail::Input(entry, value)) = &self.detail
                    && entry.id == "reinstall-native" =>
            {
                if value.trim() == "pacman" {
                    let review = crate::advanced::Review {
                        id: entry.id,
                        input: "pacman".into(),
                        description: "Sample plan for Arch Linux\n\nPackage manager    pacman\nInstalled packages    7\nAvailable to reinstall    7\n\nWindows preview only. No packages will change.".into(),
                    };
                    self.detail = Some(Detail::Confirm(
                        *entry,
                        Box::new(super::local::Job::Advanced(review)),
                    ));
                } else {
                    self.report(
                        "Package manager",
                        Err("The sample system uses pacman. Go back and choose pacman.".into()),
                    );
                }
            }
            _ => self.report(
                "Windows UI preview",
                Ok("This action requires Linux. No command was run.".into()),
            ),
        }
        Some(top())
    }

    pub(super) fn sample_check(&self, id: super::Id) -> String {
        let output = match id {
            "space" => "/dev/sda2   ext4   39.7 GiB total   3.1 GiB used   36.6 GiB free",
            "devices" => {
                "sda    40 GiB\n  sda1    300 MiB   vfat   /boot\n  sda2   39.7 GiB   ext4   /"
            }
            "logs" => "Active and archived journals use 48 MiB.",
            "orphans" => "No orphaned packages found.",
            "cache" => "612 MiB   /var/cache/pacman/pkg",
            "preview-cache" => "8 old archives could free 124 MiB.",
            "services" => "No failed units.",
            "boot" => "Kernel 1.8 s + userspace 4.2 s = 6.0 s",
            "errors" => "No errors recorded during this boot.",
            "memory" => "Memory   1.7 GiB used   4.7 GiB total\nSwap     0 GiB used   2 GiB total",
            "cpu" => &self.system.cpu,
            "addresses" => "lo      127.0.0.1/8\nenp0s3  192.0.2.10/24",
            "routes" => "default via 192.0.2.1 dev enp0s3",
            _ => "Run this check on Linux to see the result.",
        };
        format!("Sample output\n{output}")
    }

    fn simulate_review(&mut self) {
        let Some(Detail::Review(review)) = &self.detail else {
            return;
        };
        for item in self.items.iter_mut().filter(|i| review.ids.contains(&i.id)) {
            if let Some(on) = item.switch_state() {
                item.set_switch_state(!on);
                if !self.changed.contains(&item.id) {
                    self.changed.push(item.id);
                }
            } else if item.page == Page::Apps {
                item.installed = !review.removal;
                if let Some(packages) = &mut self.system.packages {
                    if item.installed {
                        packages.insert(item.id.into());
                    } else {
                        packages.remove(item.id);
                    }
                }
            }
        }
        self.queue.retain(|id| !review.ids.contains(id));
        self.report(review.title, Ok("Preview only. No command was run.".into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_restores_one_change_and_preserves_unrelated_changes() {
        use super::super::time_machine::Command;
        let (mut app, _) = App::new();
        let start = app.machine.log.changes.len();
        let state = |app: &App, id| {
            app.items
                .iter()
                .find(|i| i.id == id)
                .unwrap()
                .switch_state()
        };
        let before = state(&app, "edit-path");
        let other = state(&app, "full-path");
        let _ = app.activate(Action::Run("edit-path"));
        let _ = app.activate(Action::Run("full-path"));
        let _ = app.activate(Action::Page(Page::TimeMachine));
        let _ = app.activate(Action::Time(Command::Undo(start)));
        assert!(app.warning_open());
        assert_eq!(app.focus, Some(Action::Back));
        let _ = app.activate(Action::Back);
        assert_ne!(state(&app, "edit-path"), before);
        let _ = app.activate(Action::Time(Command::Undo(start)));
        let _ = app.activate(Action::Apply);
        assert_eq!(state(&app, "edit-path"), before);
        assert_ne!(state(&app, "full-path"), other);
        let _ = app.activate(Action::Time(Command::Rollback(start)));
        let _ = app.activate(Action::Apply);
        assert_eq!(state(&app, "full-path"), other);
        assert!(app.machine.log.changes[start..].iter().all(|c| c.undone));
    }

    #[test]
    fn preview_changes_only_the_open_window() {
        let (mut app, _) = App::new();
        let switch = |app: &App| {
            app.items
                .iter()
                .find(|i| i.id == "edit-path")
                .unwrap()
                .switch_state()
        };
        assert_eq!(switch(&app), Some(false));
        for expected in [true, false] {
            let _ = app.activate(Action::Run("edit-path"));
            assert!(app.detail.is_none());
            assert_eq!(switch(&app), Some(expected));
            assert!(app.busy.is_none());
        }
        let _ = app.activate(Action::Toggle("font-manager"));
        let _ = app.activate(Action::Review);
        let _ = app.activate(Action::Apply);
        assert!(app.queue.is_empty());
        assert!(
            app.items
                .iter()
                .any(|i| i.id == "font-manager" && i.installed)
        );
        let (fresh, _) = App::new();
        assert!(
            fresh
                .items
                .iter()
                .any(|i| i.id == "font-manager" && !i.installed)
        );
        let _ = app.activate(Action::Remove("font-manager"));
        let _ = app.activate(Action::Apply);
        assert!(!app.system.packages.unwrap().contains("font-manager"));
    }

    #[test]
    fn preview_keeps_external_actions_in_the_window() {
        let (mut app, _) = App::new();
        assert!(app.tools.iter().any(|t| t.title == "Desktop effects"));
        for action in [
            Action::Open(0),
            Action::Health,
            Action::Set(Choice::Install),
        ] {
            let _ = app.activate(action);
            assert!(matches!(
                app.detail,
                Some(Detail::Report {
                    title: "Windows UI preview",
                    ..
                })
            ));
            assert!(app.busy.is_none());
            let _ = app.activate(Action::Back);
        }
        let _ = app.activate(Action::Refresh);
        assert!(app.busy.is_none());
    }
}
