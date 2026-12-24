// Made by Nordan
use super::{Action, App, Choice, Icon, Id, Kind, Palette, Screen, Status, label, line, panel};
use crate::gui::settings::{Appearance, Choice::*, Updates};
use iced::widget::{column, container, row, text};
use iced::{Center, Fill};

const THEMES: &[(Choice, Id)] = &[
    (Theme(Appearance::System), "System"),
    (Theme(Appearance::Dark), "Dark"),
    (Theme(Appearance::Light), "Light"),
];
const DAYS: &[(Choice, Id)] = &[
    (Interval(0), "Never"),
    (Interval(1), "Daily"),
    (Interval(7), "7 days"),
    (Interval(30), "30 days"),
];
const MODES: &[(Choice, Id)] = &[
    (Update(Updates::Off), "Off"),
    (Update(Updates::Notify), "Notify"),
    (Update(Updates::Install), "Install"),
];

fn section<'a>(p: Palette, title: Id, rows: Vec<Screen<'a>>) -> Screen<'a> {
    let mut group = column![];
    for (n, item) in rows.into_iter().enumerate() {
        if n > 0 {
            group = group.push(line(p));
        }
        group = group.push(item);
    }
    column![
        label(p, title),
        container(group).padding([2, 14]).style(panel(p, p.card))
    ]
    .spacing(8)
    .into()
}

fn setting<'a>(p: Palette, title: Id, note: impl Into<String>, control: Screen<'a>) -> Screen<'a> {
    let mut desc = column![text(title).size(14).color(p.ink)]
        .width(Fill)
        .spacing(3);
    let note = note.into();
    if !note.is_empty() {
        desc = desc.push(text(note).size(12).color(p.sub));
    }
    container(row![desc, control].align_y(Center).spacing(14))
        .padding([11, 0])
        .into()
}

impl App {
    pub(in crate::gui) fn settings_actions(&self) -> Vec<Choice> {
        let mut actions: Vec<_> = THEMES.iter().chain(DAYS).map(|p| p.0).collect();
        actions.extend([AfterKernel, CheckTweaks, Guide, Tips]);
        actions.extend(MODES.iter().map(|p| p.0));
        if matches!(self.update_status, Status::Available(_)) {
            actions.push(Install);
        }
        if !matches!(self.update_status, Status::Installed(_) | Status::Checking) {
            actions.push(CheckUpdates);
        }
        actions.extend([Support, Website]);
        actions
    }

    fn choices(&self, choices: &[(Choice, Id)], active: Choice) -> Screen<'_> {
        let mut chips = row![].spacing(6);
        for &(value, title) in choices {
            chips = chips.push(self.control(
                Action::Set(value),
                text(title).size(12),
                if active == value {
                    Kind::Active
                } else {
                    Kind::Soft
                },
                false,
            ));
        }
        chips.into()
    }

    fn switch(&self, choice: Choice, on: bool) -> Screen<'_> {
        self.control(
            Action::Set(choice),
            text(if on { "On" } else { "Off" })
                .size(12)
                .center()
                .width(32),
            if on { Kind::Active } else { Kind::Soft },
            false,
        )
    }

    pub(super) fn settings_page(&self) -> Screen<'_> {
        let p = self.palette();
        let prefs = &self.prefs;
        let button = |choice, title, icon| self.small(Action::Set(choice), title, icon, Kind::Soft);
        let mut body = column![].spacing(16);
        if let Some(error) = &self.config_error {
            body = body.push(text(error).size(13).color(p.error));
        }
        let details = match &self.drift {
            Some((0, _)) if prefs.tracked.is_empty() => {
                "Change a saved desktop setting to start tracking it.".into()
            }
            Some((0, _)) => "No tracked settings are available in this session.".into(),
            Some((n, changed)) if changed.is_empty() => format!("Checked {n} settings. All match."),
            Some((_, changed)) => format!(
                "Changed since you last applied them: {}",
                changed.join(", ")
            ),
            None if prefs.checked > 0 => format!(
                "Last checked {} days ago.",
                crate::gui::settings::now().saturating_sub(prefs.checked) / 86400
            ),
            None => "No checks yet.".into(),
        };
        let mut about = vec![
            setting(
                p,
                "Version",
                "",
                text(match env!("CARGO_PKG_VERSION") {
                    "0.0.0" => "Development",
                    version => version,
                })
                .color(p.sub)
                .size(13)
                .into(),
            ),
            setting(
                p,
                "New versions",
                "Check for signed LinuxCraft updates at startup.",
                self.choices(MODES, Update(prefs.updates)),
            ),
        ];
        let mut actions = row![].spacing(6);
        if matches!(self.update_status, Status::Available(_)) {
            actions = actions.push(self.small(
                Action::Set(Install),
                "Install now",
                Icon::Check,
                Kind::Primary,
            ));
        }
        if !matches!(self.update_status, Status::Installed(_) | Status::Checking) {
            actions = actions.push(button(CheckUpdates, "Check now", Icon::Refresh));
        }
        about.extend([
            setting(
                p,
                "Update status",
                self.update_status.note(),
                actions.into(),
            ),
            setting(
                p,
                "Support",
                "",
                button(Support, "support@windowcraft.dev", Icon::Chevron),
            ),
            setting(
                p,
                "Website",
                "",
                button(Website, "windowcraft.dev", Icon::Chevron),
            ),
        ]);
        body.push(section(
            p,
            "General",
            vec![setting(
                p,
                "Theme",
                "Follow the desktop or choose a fixed theme.",
                self.choices(THEMES, Theme(prefs.appearance)),
            )],
        ))
        .push(section(
            p,
            "Reverted tweaks",
            vec![
                setting(
                    p,
                    "Check automatically",
                    "Compare saved settings at startup.",
                    self.choices(DAYS, Interval(prefs.days)),
                ),
                setting(
                    p,
                    "Check after kernel updates",
                    "Check again when the running kernel changes.",
                    self.switch(AfterKernel, prefs.after_kernel),
                ),
                setting(
                    p,
                    "Saved settings",
                    details,
                    button(CheckTweaks, "Check now", Icon::Refresh),
                ),
            ],
        ))
        .push(section(
            p,
            "Introduction and tips",
            vec![
                setting(
                    p,
                    "Getting started",
                    "Review shortcuts and how to apply changes.",
                    button(Guide, "Show", Icon::Eye),
                ),
                setting(
                    p,
                    "Page tips",
                    "Show a short hint at the top of each page.",
                    self.switch(Tips, prefs.tips),
                ),
            ],
        ))
        .push(section(p, "About", about))
        .into()
    }
}
