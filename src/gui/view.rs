// Made by Nordan
use super::settings::Choice;
use super::smooth::smooth;
use super::updates::Status;
use super::{Action, App, Detail, Id, Message, Screen, item_action};
mod accent;
mod controls;
mod guide;
mod notice;
mod overview;
pub(super) use overview::SPIN_FRAMES;
mod preferences;
mod timeline;
use crate::catalog::{Item, Mode, Page, preview};
use crate::icons::Icon;
use iced::widget::{button, column, container, row, scrollable, space, stack, text, text_input};
use iced::{Border, Center, Color, Fill, Font, Theme, color, font};

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub base: Color,
    pub ink: Color,
    panel: Color,
    card: Color,
    line: Color,
    hover: Color,
    sub: Color,
    muted: Color,
    accent: Color,
    check: Color,
    warm: Color,
    edge: Color,
    highlight: Color,
    pressed: Color,
    error: Color,
}

impl App {
    pub(super) fn palette(&self) -> Palette {
        let mut p = if self.light() {
            Palette {
                base: color!(0xf2f1ef),
                ink: color!(0x202126),
                panel: color!(0xfafbfc),
                card: color!(0xffffff),
                line: color!(0xdad9d7),
                hover: color!(0xefeeec),
                sub: color!(0x474b53),
                muted: color!(0x64666f),
                accent: color!(0x934609),
                check: color!(0xffb452),
                warm: color!(0xffecd4),
                edge: color!(0xe4b682),
                highlight: color!(0x803902),
                pressed: color!(0xf29a39),
                error: color!(0x9b2e2e),
            }
        } else {
            Palette {
                base: color!(0x151414),
                ink: color!(0xf4f3ef),
                panel: color!(0x1f1e1e),
                card: color!(0x262525),
                line: color!(0x3c3a3a),
                hover: color!(0x343232),
                sub: color!(0xb7bac4),
                muted: color!(0xa2a6b0),
                accent: color!(0xffb452),
                check: color!(0xffb452),
                warm: color!(0x423529),
                edge: color!(0x63503b),
                highlight: color!(0xffc97e),
                pressed: color!(0xf29a39),
                error: color!(0xff978c),
            }
        };
        let chosen = self.accent_draft.unwrap_or(self.prefs.accent);
        if chosen != Default::default() {
            p.apply_accent(chosen, self.light());
        }
        p
    }
}

pub(super) const MONO: Font = Font::with_name("JetBrainsMono Nerd Font");
const FOOTER_HEIGHT: u32 = 55;
const STRONG: Font = Font {
    weight: font::Weight::Semibold,
    ..MONO
};

fn frame(color: Color, radius: f32) -> Border {
    Border {
        color,
        radius: radius.into(),
        width: 1.,
    }
}

fn panel(p: Palette, background: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(background.into()),
        border: frame(p.line, 12.),
        ..Default::default()
    }
}

fn line<'a>(p: Palette) -> Screen<'a> {
    container(space().height(1).width(Fill))
        .style(move |_| container::background(p.line))
        .into()
}

fn viewport<'a>(content: impl Into<Screen<'a>>) -> scrollable::Scrollable<'a, Message> {
    scrollable(content)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::hidden(),
        ))
        .width(Fill)
        .height(Fill)
}

fn label<'a>(p: Palette, s: Id) -> Screen<'a> {
    text(s).size(13).font(STRONG).color(p.sub).into()
}

fn button_content<'a>(content: impl Into<Screen<'a>>, height: f32) -> Screen<'a> {
    // The mono font's cap height sits just above its line box center.
    container(content)
        .center_y(height)
        .align_x(Center)
        .padding(iced::Padding::ZERO.top(2))
        .into()
}

fn risk_dot() -> Screen<'static> {
    container(space().width(8).height(8))
        .style(|_| container::Style {
            background: Some(color!(0xf04e52).into()),
            border: iced::border::rounded(4),
            ..Default::default()
        })
        .into()
}

fn icon(page: Page) -> Icon {
    match page {
        Page::Overview => Icon::Gauge,
        Page::Apps => Icon::Apps,
        Page::Tweaks => Icon::Tweaks,
        Page::Updates => Icon::Refresh,
        Page::Storage => Icon::Disc,
        Page::Diagnostics => Icon::Wrench,
        Page::TimeMachine => Icon::History,
        Page::Settings => Icon::Settings,
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Plain,
    Nav,
    Switch,
    Soft,
    Active,
    Primary,
}

struct ListRow<'a> {
    group: Id,
    action: Option<Action>,
    selected: bool,
    switch: bool,
    content: Screen<'a>,
}

impl<'a> ListRow<'a> {
    fn view(self, app: &App, first: bool, last: bool) -> Screen<'a> {
        let padding = [8, 15];
        let Some(action) = self.action else {
            return container(self.content).width(Fill).padding(padding).into();
        };
        let p = app.palette();
        let focused = app.focus == Some(action);
        let selected = self.selected;
        let switch = self.switch;
        let inner = if focused { 9. } else { 0. };
        let radius = iced::border::top(if first { 12. } else { inner }).bottom(if last {
            12.
        } else {
            inner
        });
        button(self.content)
            .width(Fill)
            .padding(padding)
            .on_press_maybe(app.busy.is_none().then_some(Message::Activate(action)))
            .style(move |_, status| {
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                let background = if selected {
                    focused.then_some(p.check.scale_alpha(0.10).into())
                } else {
                    ((hovered && !switch) || focused).then_some(p.hover.into())
                };
                let border = if focused && !matches!(action, Action::Toggle(_)) {
                    Border {
                        color: p.accent,
                        width: 2.,
                        radius,
                    }
                } else {
                    Border {
                        color: Color::TRANSPARENT,
                        width: 0.,
                        radius,
                    }
                };
                button::Style {
                    background,
                    border,
                    text_color: p.ink,
                    ..Default::default()
                }
            })
            .into()
    }
}

impl App {
    fn control<'a>(
        &self,
        action: Action,
        content: impl Into<Screen<'a>>,
        kind: Kind,
        wide: bool,
    ) -> Screen<'a> {
        let p = self.palette();
        let focused = self.focus == Some(action);
        let enabled = self.busy.is_none();
        let content = match kind {
            Kind::Switch => container(content).center_y(38).into(),
            _ if wide => button_content(content, controls::ROW_HEIGHT),
            _ => button_content(content, 32.),
        };
        let mut b = button(content)
            .padding([0, 10])
            .on_press_maybe(enabled.then_some(Message::Activate(action)))
            .style(move |_, status| {
                let (bg, fg, edge) = match kind {
                    Kind::Plain | Kind::Switch => (Color::TRANSPARENT, p.sub, Color::TRANSPARENT),
                    Kind::Nav => (Color::TRANSPARENT, p.accent, Color::TRANSPARENT),
                    Kind::Soft => (p.card, p.ink, p.line),
                    Kind::Active => (p.warm, p.accent, p.edge),
                    Kind::Primary => (p.check, Color::BLACK, p.check),
                };
                let (bg, fg) = match status {
                    _ if matches!(kind, Kind::Switch | Kind::Nav) => (bg, fg),
                    button::Status::Hovered if matches!(kind, Kind::Primary) => {
                        (accent::mix(p.check, Color::WHITE, 0.18), fg)
                    }
                    button::Status::Pressed if matches!(kind, Kind::Primary) => (p.pressed, fg),
                    button::Status::Hovered => (p.hover, p.ink),
                    button::Status::Pressed => (p.base, p.accent),
                    button::Status::Disabled => (p.panel, p.muted),
                    _ => (bg, fg),
                };
                button::Style {
                    background: Some(bg.into()),
                    text_color: fg,
                    border: if focused {
                        Border {
                            width: 2.,
                            ..frame(
                                if matches!(kind, Kind::Primary) {
                                    p.ink
                                } else {
                                    p.accent
                                },
                                8.,
                            )
                        }
                    } else {
                        frame(edge, 8.)
                    },
                    ..Default::default()
                }
            });
        if wide {
            b = b.width(Fill).height(controls::ROW_HEIGHT)
        }
        b.into()
    }

    fn small<'a>(&self, action: Action, title: Id, glyph: Icon, kind: Kind) -> Screen<'a> {
        let p = self.palette();
        let color = match kind {
            Kind::Primary => Color::BLACK,
            Kind::Active => p.accent,
            _ => p.sub,
        };
        let mut content = row![glyph.view(16., color)].align_y(Center).spacing(7);
        if !title.is_empty() {
            content = content.push(text(title).size(13).font(STRONG))
        }
        self.control(action, content, kind, false)
    }

    fn sidebar(&self) -> Screen<'_> {
        let p = self.palette();
        let mut nav = column![].spacing(4).width(Fill);
        if self.collapsed {
            nav = nav
                .push(self.small(Action::Collapse, "", Icon::PanelOpen, Kind::Plain))
                .push(self.small(Action::Search, "", Icon::Search, Kind::Plain));
        } else {
            // Downsample the engraved artwork once, before the software renderer draws it.
            static MARK: std::sync::LazyLock<iced::widget::image::Handle> =
                std::sync::LazyLock::new(|| {
                    let pixels = image::load_from_memory(super::PENGUIN)
                        .expect("validated window icon")
                        .thumbnail_exact(36, 36)
                        .into_rgba8();
                    iced::widget::image::Handle::from_rgba(36, 36, pixels.into_raw())
                });
            let mark = iced::widget::image(MARK.clone()).width(36).height(36);
            let empty = self.query.is_empty();
            let search = text_input("Search tasks…", &self.query)
                .id("search")
                .width(Fill)
                .padding(iced::Padding {
                    left: 32.,
                    right: if empty { 57. } else { 10. },
                    ..iced::Padding::new(9.)
                })
                .size(13)
                .on_input_maybe(self.busy.is_none().then_some(Message::Query))
                .style(move |_, status| text_input::Style {
                    background: p.card.into(),
                    value: p.ink,
                    placeholder: p.muted,
                    icon: p.muted,
                    selection: p.warm,
                    border: frame(
                        match status {
                            text_input::Status::Focused { .. } => p.accent,
                            text_input::Status::Hovered => p.muted,
                            text_input::Status::Active => color!(0x70747e),
                            text_input::Status::Disabled => p.line,
                        },
                        8.,
                    ),
                });
            let mut hints =
                row![Icon::Search.view(16., p.muted), space().width(Fill)].align_y(Center);
            if empty {
                hints = hints.push(text("Ctrl K").size(11).color(p.muted));
            }
            nav = nav
                .push(
                    row![
                        mark,
                        text("LinuxCraft").font(STRONG).size(18),
                        space().width(Fill),
                        self.small(Action::Collapse, "", Icon::PanelClose, Kind::Plain)
                    ]
                    .spacing(6)
                    .align_y(Center)
                    .padding([6, 3]),
                )
                .push(space().height(4))
                .push(stack![
                    search,
                    container(hints).padding([0, 10]).center_y(Fill)
                ])
                .push(space().height(7));
        }
        let show_selection =
            self.query.is_empty() && (self.detail.is_none() || self.warning_open());
        for (title, pages) in [
            ("System", &[Page::Overview][..]),
            ("Modules", &[Page::Apps, Page::Tweaks, Page::Updates][..]),
            (
                "Tools",
                &[Page::Storage, Page::Diagnostics, Page::TimeMachine][..],
            ),
        ] {
            if !self.collapsed {
                nav = nav.push(container(text(title).size(12).color(p.muted)).padding([6, 10]));
            }
            let mut tabs = column![].spacing(controls::GAP).width(Fill);
            let mut indicator: Screen<'_> = space().into();
            for (index, &page) in pages.iter().enumerate() {
                let active = show_selection && self.page == page;
                if active {
                    indicator =
                        controls::indicator(p, Action::Page(pages[0]), index, self.desktop_motion);
                }
                let color = if active { p.accent } else { p.sub };
                let mut content = row![icon(page).view(17., color)]
                    .spacing(10)
                    .align_y(Center);
                if !self.collapsed {
                    content = content.push(text(page.title()).size(14));
                    let count = if page == Page::TimeMachine {
                        self.machine.log.drift(&self.items).len()
                    } else {
                        self.items
                            .iter()
                            .filter(|i| i.page == page && self.queue.contains(&i.id))
                            .count()
                    };
                    if count > 0 {
                        content = content
                            .push(space().width(Fill))
                            .push(text(count).size(12).color(p.accent))
                    }
                }
                tabs = tabs.push(self.control(
                    Action::Page(page),
                    content,
                    if active { Kind::Nav } else { Kind::Plain },
                    true,
                ));
            }
            nav = nav.push(stack![tabs].push_under(indicator));
        }
        let selected =
            self.page == Page::Settings && self.detail.is_none() && self.query.is_empty();
        let settings = self.small(
            Action::Page(Page::Settings),
            if self.collapsed { "" } else { "Settings" },
            Icon::Settings,
            if selected { Kind::Active } else { Kind::Plain },
        );
        let theme = self.small(
            Action::Set(Choice::QuickTheme),
            "",
            if self.light() { Icon::Moon } else { Icon::Sun },
            Kind::Plain,
        );
        let foot: Screen<'_> = if self.collapsed {
            nav = nav.push(theme);
            settings
        } else {
            row![settings, space().width(Fill), theme]
                .align_y(Center)
                .into()
        };
        container(column![
            smooth(viewport(nav), self.desktop_motion),
            space().height(8),
            line(p),
            container(foot).center_y(FOOTER_HEIGHT)
        ])
        .width(self.sidebar_width())
        .height(Fill)
        .padding(iced::Padding::new(10.).bottom(1))
        .style(panel(p, p.panel))
        .into()
    }

    fn header(&self) -> Screen<'_> {
        let p = self.palette();
        let detail = self.detail.as_ref().filter(|_| !self.warning_open());
        let (section, title) = match detail {
            Some(Detail::Restore(_)) => ("Tools", "Time Machine"),
            Some(Detail::Review(review)) => ("Review", review.title),
            Some(Detail::Input(entry, _)) => ("Task", entry.title),
            Some(Detail::Confirm(entry, _)) => ("Review", entry.title),
            Some(Detail::Report { title, .. }) => ("Result", *title),
            None if !self.query.is_empty() => ("Search", "Results"),
            None => (
                match self.page {
                    Page::Overview => "",
                    Page::Settings => "LinuxCraft",
                    Page::Storage | Page::Diagnostics | Page::TimeMachine => "Tools",
                    _ => "Modules",
                },
                self.page.title(),
            ),
        };
        let mut header = row![].align_y(Center).spacing(10);
        if !section.is_empty() {
            header = header
                .push(text(section).size(14).color(p.muted))
                .push(text("/").color(p.muted).size(14));
        }
        header = header
            .push(text(title).font(STRONG).size(19))
            .push(space().width(Fill));
        if detail.is_some() {
            header = header.push(self.small(Action::Back, "Back", Icon::Undo, Kind::Soft));
        } else {
            if self.page == Page::Diagnostics && self.query.is_empty() {
                header = header.push(self.small(
                    Action::Health,
                    "Health check",
                    Icon::Gauge,
                    Kind::Soft,
                ));
            }
            if self.page == Page::Apps && self.query.is_empty() {
                if self.selected_apps().next().is_some() {
                    header = header.push(self.small(
                        Action::CopyApps,
                        if self.copied { "Copied" } else { "Copy list" },
                        Icon::Layers,
                        Kind::Soft,
                    ));
                }
                header = header.push(self.small(
                    Action::PasteApps,
                    "Paste list",
                    Icon::Apps,
                    Kind::Soft,
                ));
            }
            if self.page == Page::Overview && self.query.is_empty() {
                let (title, glyph) = if self.rotate_logo() {
                    ("Stop rotation", Icon::Pause)
                } else {
                    ("Rotate logo", Icon::Play)
                };
                let narrow = self.window_width - self.sidebar_width() < 660.;
                header = header.push(self.small(
                    Action::RotateLogo,
                    if narrow { "" } else { title },
                    glyph,
                    Kind::Soft,
                ));
            }
            header = header.push(self.small(Action::Refresh, "Refresh", Icon::Refresh, Kind::Soft));
            if self.page == Page::Overview && self.query.is_empty() {
                header = header.push(self.small(
                    Action::Copy,
                    if self.copied { "Copied" } else { "Copy report" },
                    Icon::Layers,
                    Kind::Soft,
                ));
            }
        }
        container(header).center_y(62).padding([0, 20]).into()
    }

    fn sidebar_width(&self) -> f32 {
        if self.collapsed { 60. } else { 229. }
    }

    fn row_action(&self, action: Action, title: Id, risky: bool) -> Screen<'static> {
        let p = self.palette();
        let running = matches!(action, Action::Run(id) if self.running.contains(&id));
        let mut label = row![].align_y(Center).spacing(6);
        if matches!(action, Action::Run(_)) {
            label = label.push(Icon::Play.view(14., p.accent));
        }
        let label = label.push(
            text(if running { "Running..." } else { title })
                .font(STRONG)
                .size(12),
        );
        let control = button(button_content(label, 28.))
            .padding([0, 10])
            .on_press_maybe((self.busy.is_none() && !running).then_some(Message::Activate(action)))
            .style(move |_, status| {
                let (fill, edge, ink) = match status {
                    button::Status::Hovered => {
                        (accent::mix(p.warm, p.check, 0.12), p.check, p.accent)
                    }
                    button::Status::Pressed => (p.check, p.check, Color::BLACK),
                    button::Status::Disabled => (p.panel, p.line, p.muted),
                    _ => (p.warm, p.edge, p.accent),
                };
                button::Style {
                    background: Some(fill.into()),
                    border: frame(edge, 8.),
                    text_color: ink,
                    ..Default::default()
                }
            });
        if risky {
            row![risk_dot(), control].align_y(Center).spacing(9).into()
        } else {
            control.into()
        }
    }

    fn items(&self) -> Screen<'_> {
        let p = self.palette();
        let mut list = column![].spacing(10);
        let mut group = "";
        let mut rows = column![];
        let tasks = self.visible().map(|item| self.item(item));
        let tools = self.visible_tools().map(|(index, tool)| {
            let content = row![
                column![
                    text(&tool.title).size(14).color(p.ink),
                    text(&tool.detail).size(12).color(p.sub)
                ]
                .spacing(1)
                .width(Fill),
                self.row_action(Action::Open(index), "Open", tool.high_risk())
            ]
            .align_y(Center)
            .spacing(12);
            ListRow {
                group: tool.group,
                action: Some(Action::Open(index)),
                selected: false,
                switch: false,
                content: content.into(),
            }
        });
        let local = self.visible_local().map(|entry| {
            let content = row![
                column![
                    text(entry.title).size(14).color(p.ink),
                    text(entry.detail).size(12).color(p.sub)
                ]
                .spacing(1)
                .width(Fill),
                self.row_action(
                    Action::Local(entry),
                    if entry.input.is_some() {
                        "Set up"
                    } else if matches!(entry.id, "history" | "list-profiles") {
                        "Show"
                    } else {
                        "Review"
                    },
                    entry.detail.starts_with("High risk")
                )
            ]
            .align_y(Center)
            .spacing(12);
            ListRow {
                group: entry.group,
                action: Some(Action::Local(entry)),
                selected: false,
                switch: false,
                content: content.into(),
            }
        });
        let mut entries = tasks.chain(local).chain(tools).peekable();
        while let Some(entry) = entries.next() {
            let first = entry.group != group;
            if first {
                group = entry.group;
                list = list.push(label(p, group));
            } else {
                rows = rows.push(line(p));
            }
            let mut last = entries.peek().is_none_or(|next| next.group != group);
            if entry.selected {
                let mut selection = column![entry.view(self, first, last)];
                while let Some(next) = entries.next_if(|next| next.group == group && next.selected)
                {
                    last = entries.peek().is_none_or(|next| next.group != group);
                    selection = selection
                        .push(container(line(p)).padding([0, 15]))
                        .push(next.view(self, false, last));
                }
                let radius = iced::border::top(if first { 12. } else { 9. }).bottom(if last {
                    12.
                } else {
                    9.
                });
                rows =
                    rows.push(
                        container(selection)
                            .width(Fill)
                            .style(move |_| container::Style {
                                background: Some(p.warm.into()),
                                border: Border {
                                    color: p.check,
                                    width: 2.,
                                    radius,
                                },
                                ..Default::default()
                            }),
                    );
            } else {
                rows = rows.push(entry.view(self, first, last));
            }
            if last {
                list = list.push(container(rows).style(panel(p, p.card)));
                rows = column![];
            }
        }
        if group.is_empty() {
            let note = match (self.page, self.query.is_empty(), self.filter) {
                (Page::Apps, true, "All") => {
                    "No supported package manager detected. LinuxCraft checks for pacman, APT and DNF."
                }
                (Page::Tweaks, true, _) => {
                    "No supported desktop settings found. Start a desktop session and select Refresh."
                }
                (Page::Apps, true, "Installed") => {
                    "None of the apps in this catalog are installed."
                }
                (_, true, _) => "No matching tools are available on this system.",
                _ => "No matching tasks. Try a shorter search or press Esc.",
            };
            return text(note).size(15).color(p.sub).into();
        }
        if self.page == Page::Tweaks && self.query.is_empty() && self.filter == "Changed" {
            return column![
                text("Settings changed in this window. Use a switch to change it again.")
                    .size(13)
                    .color(p.sub),
                list
            ]
            .spacing(10)
            .into();
        }
        list.into()
    }

    fn item<'a>(&self, item: &'a Item) -> ListRow<'a> {
        let p = self.palette();
        let action = item_action(item);
        if let Some(on) = item.switch_state() {
            let content = row![
                text(item.title).size(14).color(p.ink).width(Fill),
                container(controls::switch(
                    p,
                    action,
                    on ^ self.running.contains(&item.id),
                    self.desktop_motion
                ))
                .center_y(35)
            ]
            .align_y(Center)
            .spacing(10);
            return ListRow {
                group: item.group,
                action: Some(action),
                selected: false,
                switch: true,
                content: content.into(),
            };
        }
        let chosen = !item.installed && self.queue.contains(&item.id);
        let mut content = row![].align_y(Center).spacing(12);
        if item.page == Page::Apps || matches!(action, Action::Toggle(_)) {
            content = content.push(controls::checkbox(p, chosen, item.installed));
        }
        content = content.push(
            column![
                text(item.title).size(14).color(p.ink),
                text(&item.detail).size(12).color(p.sub)
            ]
            .spacing(1)
            .width(Fill),
        );
        let removable = item.installed && crate::catalog::removal::plan(item).is_ok();
        if removable {
            content = content.push(self.row_action(action, "Remove", true));
        } else if item.installed {
            content = content.push(text("Installed").size(12).color(p.sub))
        } else if item.high_risk() && matches!(action, Action::Toggle(_)) {
            content = content.push(self.row_action(
                action,
                if chosen { "Deselect" } else { "Select" },
                true,
            ));
        } else if item.step.mode == Mode::Inspect && matches!(action, Action::Run(_)) {
            content = content.push(self.row_action(action, "Run check", false));
        } else if !matches!(action, Action::Toggle(_)) {
            let title = match item.id {
                "trim-cache" => "Trim cache",
                "flatpak-unused" => "Remove unused",
                _ if item.high_risk() => "Run",
                _ => "Review",
            };
            content = content.push(self.row_action(action, title, item.high_risk()));
        }
        ListRow {
            group: item.group,
            action: (!item.installed || removable).then_some(action),
            selected: chosen,
            switch: false,
            content: content.into(),
        }
    }

    fn detail<'a>(&self, detail: &'a Detail) -> Screen<'a> {
        let p = self.palette();
        let (note, body, color) = match detail {
            Detail::Restore(_) => return space().into(),
            Detail::Input(entry, value) => {
                return column![
                    text(entry.detail)
                        .size(14)
                        .color(if entry.detail.starts_with("High risk") {
                            p.error
                        } else {
                            p.sub
                        }),
                    text_input(entry.input.unwrap_or_default(), value)
                        .id("local-input")
                        .on_input(Message::Input)
                        .on_submit(Message::Activate(Action::Apply))
                        .size(14)
                        .padding(12)
                        .style(move |_, status| text_input::Style {
                            background: p.card.into(),
                            value: p.ink,
                            placeholder: p.muted,
                            icon: p.muted,
                            selection: p.warm,
                            border: frame(
                                match status {
                                    text_input::Status::Focused { .. } => p.accent,
                                    text_input::Status::Hovered => p.muted,
                                    _ => p.line,
                                },
                                10.
                            ),
                        }),
                    guide::input(p, *entry)
                ]
                .spacing(12)
                .into();
            }
            Detail::Confirm(entry, job) => (
                entry.detail,
                job.describe(),
                if entry.detail.starts_with("High risk") || entry.id == "clear-history" {
                    p.error
                } else {
                    p.sub
                },
            ),
            Detail::Review(review) => {
                let note = match review.steps[0].mode {
                    Mode::Interactive => {
                        "Review these commands in a terminal. You can cancel before anything runs."
                    }
                    Mode::Inspect => "This command reads system information.",
                    Mode::Tweak if review.steps[0].program == "hyprctl" => {
                        "This change lasts until Hyprland reloads. Choose Save Hyprland changes to keep it."
                    }
                    Mode::Tweak if review.steps[0].program == "kwriteconfig6" => {
                        "This saves your KDE preference. Reopen Dolphin or sign in again if the change is not visible yet."
                    }
                    Mode::Tweak if review.steps[0].program == "xfconf-query" => {
                        "This saves your Xfce preference. Switch it back to undo the change."
                    }
                    Mode::Tweak => {
                        "This changes your GNOME preferences. Run the toggle again to reverse it."
                    }
                };
                let mut body = preview(&review.steps);
                if !review.warning.is_empty() {
                    body = format!("{}\n\n{body}", review.warning);
                }
                let mixed = review.steps.iter().any(|s| s.mode == Mode::Interactive)
                    && review.steps.iter().any(|s| s.mode == Mode::Tweak);
                let note = if mixed {
                    "Confirm the entire plan in your terminal. If a later step fails, earlier changes remain."
                } else {
                    note
                };
                (
                    note,
                    body,
                    if review.removal || review.warning.contains("High risk") {
                        p.error
                    } else {
                        p.sub
                    },
                )
            }
            Detail::Report { body, failed, .. } => (
                if *failed {
                    "Command did not complete"
                } else {
                    "Output"
                },
                body.clone(),
                if *failed { p.error } else { p.sub },
            ),
        };
        let mut content = column![
            text(note).size(14).color(color),
            container(text(body).size(13).color(p.ink))
                .padding(16)
                .width(Fill)
                .style(panel(p, p.base))
        ]
        .spacing(12);
        match detail {
            Detail::Confirm(_, job) => {
                let action = format!(
                    "Select {} only if the proposed action is correct.",
                    job.button()
                );
                content = content.push(guide::steps(
                    p,
                    [
                        "Check the target and the effects listed above.",
                        "Select Back if you need to change anything.",
                        &action,
                    ],
                ));
            }
            Detail::Review(review) if review.steps.iter().any(|s| s.mode == Mode::Interactive) => {
                content = content.push(guide::steps(p, [
                    "Check the targets and the proposed commands.",
                    "Select Open terminal. LinuxCraft sends the commands to the terminal for you.",
                    "Read the final list in the terminal and confirm or cancel there.",
                ]));
            }
            Detail::Review(review) if review.steps.iter().any(|s| s.mode == Mode::Tweak) => {
                content = content.push(guide::steps(
                    p,
                    [
                        "Check the setting name and the new value above.",
                        "Select Apply change to save it, or Back to leave it as it is.",
                        "Return to Desktop tweaks to see the updated switch.",
                    ],
                ));
            }
            Detail::Report {
                title: "Windows UI preview",
                ..
            } => {
                content = content.push(guide::steps(
                    p,
                    [
                        "Select Back to return to the list.",
                        "Open LinuxCraft on Linux and select the same task.",
                        "Follow the instructions there to run it on that computer.",
                    ],
                ));
            }
            _ => (),
        }
        content.into()
    }

    fn footer(&self) -> Screen<'_> {
        let p = self.palette();
        let mut bar = row![].align_y(Center).spacing(10);
        if let Some(status) = self.busy {
            bar = bar.push(text(status).color(p.sub).size(13));
        } else if let Some(Detail::Input(entry, _)) = &self.detail {
            bar = bar.push(space().width(Fill)).push(self.small(
                Action::Apply,
                if entry.id == "save-profile" {
                    "Save profile"
                } else {
                    "Review"
                },
                Icon::Eye,
                Kind::Primary,
            ));
        } else if let Some(detail) = &self.detail {
            bar = bar
                .push(self.small(
                    Action::Copy,
                    if self.copied { "Copied" } else { "Copy" },
                    Icon::Layers,
                    Kind::Soft,
                ))
                .push(space().width(Fill));
            if let Detail::Confirm(_, job) = detail {
                bar = bar.push(self.small(Action::Apply, job.button(), Icon::Check, Kind::Primary));
            } else if let Detail::Review(review) = detail {
                let (title, glyph) = if review.steps.iter().any(|s| s.mode == Mode::Interactive) {
                    ("Open terminal", Icon::Terminal)
                } else if review.steps.iter().any(|s| s.mode == Mode::Tweak) {
                    ("Apply change", Icon::Check)
                } else {
                    ("Run check", Icon::Play)
                };
                bar = bar.push(self.small(Action::Apply, title, glyph, Kind::Primary));
            }
        } else if !self.queue.is_empty() {
            bar = bar
                .push(
                    text(format!("{} selected", self.queue.len()))
                        .size(14)
                        .color(p.sub),
                )
                .push(space().width(Fill))
                .push(self.small(Action::Clear, "Clear", Icon::Close, Kind::Soft))
                .push(self.small(Action::Review, "Review selection", Icon::Eye, Kind::Primary));
        } else {
            return space().into();
        }
        container(bar)
            .padding([0, 20])
            .center_y(FOOTER_HEIGHT)
            .width(Fill)
            .into()
    }

    fn warning_dialog(&self, detail: &Detail) -> Screen<'_> {
        let p = self.palette();
        if let Detail::Restore(command) = detail {
            return self.restore_dialog(*command);
        }
        let (title, reason, next, confirm) = match detail {
            Detail::Review(review) => (
                if review.removal {
                    format!("Remove {}?", review.title)
                } else {
                    review.title.to_owned()
                },
                review.warning.trim_start_matches("High risk. ").to_owned(),
                if review
                    .steps
                    .iter()
                    .any(|step| matches!(step.program, "sudo" | "sudoedit"))
                {
                    "Confirm the change in the terminal. If sudo asks for your password, enter it there."
                } else {
                    "You can confirm or cancel this change in the terminal."
                },
                "Open terminal",
            ),
            Detail::Confirm(entry, job) => (
                entry.title.to_owned(),
                entry.detail.trim_start_matches("High risk. ").to_owned(),
                "",
                job.button(),
            ),
            _ => return space().into(),
        };
        let mut description = column![text(reason).size(14).color(p.ink)].spacing(10);
        if let Detail::Confirm(_, job) = detail {
            description = description.push(text(job.describe()).size(13).color(p.sub));
        } else {
            description = description.push(text(next).size(13).color(p.sub));
        }
        let mut buttons = row![].align_y(Center).spacing(10);
        if let Some(status) = self.busy {
            buttons = buttons.push(text(status).size(13).color(p.sub));
        } else {
            buttons = buttons
                .push(space().width(Fill))
                .push(self.control(Action::Back, text("Cancel").size(13), Kind::Soft, false))
                .push(self.control(
                    Action::Apply,
                    text(confirm).size(13).font(STRONG),
                    Kind::Primary,
                    false,
                ));
        }
        let card = container(
            column![
                row![
                    risk_dot(),
                    text("High risk").size(13).font(STRONG).color(p.error)
                ]
                .spacing(8)
                .align_y(Center),
                text(title).size(18).font(STRONG).color(p.ink),
                container(scrollable(description.width(Fill))).max_height(220),
                buttons,
            ]
            .spacing(14),
        )
        .padding(22)
        .width(Fill)
        .max_width(500)
        .style(move |_| container::Style {
            background: Some(p.card.into()),
            border: frame(p.error, 14.),
            ..Default::default()
        });
        iced::widget::opaque(
            container(card)
                .center(Fill)
                .style(|_| container::background(Color::BLACK.scale_alpha(0.52))),
        )
    }

    pub(super) fn view(&self) -> Screen<'_> {
        let p = self.palette();
        let warning = self.warning_open();
        let detail = self.detail.as_ref().filter(|_| !warning);
        let mut panel_content = column![self.header(), line(p)];
        let body = if self.system.distro.is_empty() {
            space().into()
        } else if let Some(detail) = detail {
            self.detail(detail)
        } else if self.page == Page::Overview && self.query.is_empty() {
            self.overview()
        } else if self.page == Page::TimeMachine && self.query.is_empty() {
            self.timeline()
        } else if self.page == Page::Settings && self.query.is_empty() {
            self.settings_page()
        } else {
            let groups = self.filters();
            if self.query.is_empty() && groups.len() > 2 {
                let mut filters = row![].spacing(6);
                for name in groups {
                    filters = filters.push(self.control(
                        Action::Filter(name),
                        text(name).size(12),
                        if self.filter == name {
                            Kind::Active
                        } else {
                            Kind::Soft
                        },
                        false,
                    ))
                }
                panel_content = panel_content.push(container(filters.wrap()).padding([10, 18]));
            }
            self.items()
        };
        if detail.is_none()
            && !matches!(self.page, Page::Settings | Page::TimeMachine)
            && self.query.is_empty()
        {
            let note = if matches!(
                self.update_status,
                Status::Available(_) | Status::Installed(_)
            ) {
                Some(self.update_status.note())
            } else if let Some((_, ref reverted)) = self.drift
                && !reverted.is_empty()
            {
                Some(format!(
                    "{} saved settings have changed. See Settings for details.",
                    reverted.len()
                ))
            } else if self.prefs.tips {
                Some(match self.page {
                    Page::Apps => "Select apps and press Ctrl+Enter to review the installation.",
                    Page::Tweaks => "Switches apply immediately. Open launches a settings panel.",
                    Page::Updates => "Choose updates, then review the commands before you run them.",
                    Page::Storage => "Check disk usage before cleaning old package archives.",
                    Page::Diagnostics => "Start with Health check to review memory, disk space and failed services.",
                    _ => "Press Ctrl+K to search all pages. Press Esc to clear your search.",
                }.into())
            } else {
                None
            };
            if let Some(note) = note {
                panel_content = panel_content
                    .push(container(text(note).color(p.accent).size(13)).padding([8, 20]));
            }
        }
        let content = viewport(container(body).width(Fill).padding([18, 20])).id("content");
        let fade = |top: bool| {
            let clear = p.panel.scale_alpha(0.);
            let gradient = iced::gradient::Linear::new(iced::Degrees(180.))
                .add_stop(0., if top { p.panel } else { clear })
                .add_stop(1., if top { clear } else { p.panel });
            container(space().height(17).width(Fill))
                .style(move |_| container::background(gradient))
        };
        panel_content = panel_content.push(stack![
            smooth(content, self.desktop_motion).id(iced::widget::Id::new("content")),
            container(column![fade(true), space().height(Fill), fade(false)]).padding([0, 16])
        ]);
        if !warning && (self.busy.is_some() || detail.is_some() || !self.queue.is_empty()) {
            panel_content = panel_content.push(line(p)).push(self.footer());
        }
        let layout = row![
            self.sidebar(),
            container(panel_content)
                .width(Fill)
                .height(Fill)
                .padding(1)
                .style(panel(p, p.panel))
        ]
        .padding(8)
        .spacing(9)
        .height(Fill);
        let mut screen = stack![container(layout).style(move |_| container::background(p.base))];
        if let Some(dialog) = self.detail.as_ref().filter(|_| warning) {
            screen = screen.push(self.warning_dialog(dialog));
        } else if let Some(notice) = &self.notice {
            screen = screen.push(notice::view(p, notice));
        }
        screen.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Step;

    #[test]
    fn desktop_switch_applies_the_opposite_of_the_current_value_in_place() {
        let (mut app, _) = App::new();
        app.busy = None;
        app.page = Page::Tweaks;
        app.items.clear();
        app.prefs.history = false;
        app.config_error = Some("In-memory settings only".into());
        app.items.push(Item {
            id: "edit-path",
            page: Page::Tweaks,
            group: "Dolphin",
            title: "Editable location bar",
            detail: String::new(),
            installed: false,
            step: Step {
                mode: Mode::Tweak,
                program: "kwriteconfig6",
                args: vec!["--key", "EditableUrl", "true"],
            },
        });
        for (next, on) in [("true", false), ("false", true)] {
            app.items[0].step.args[2] = next;
            assert_eq!(app.items[0].switch_state(), Some(on));
            let action = app.item(&app.items[0]).action.unwrap();
            assert_eq!(action, Action::Run("edit-path"));
            let _ = app.activate(action);
            if app.running.contains(&"edit-path") {
                let _ = app.finish_inline("edit-path", Ok(String::new()));
            }
            assert!(app.detail.is_none());
            assert_eq!(app.items[0].switch_state(), Some(!on));
            assert!(app.queue.is_empty());
        }
        app.items[0].step.mode = Mode::Interactive;
        assert_eq!(app.items[0].switch_state(), None);
        app.items[0].step.mode = Mode::Tweak;
        app.items[0].step.args[2] = "1";
        assert_eq!(app.items[0].switch_state(), None);
    }
}
