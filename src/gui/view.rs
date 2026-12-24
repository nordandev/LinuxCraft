// Made by Nordan
use super::settings::Choice;
use super::updates::Status;
use super::{Action, App, Detail, Id, Message, Screen, item_action};
mod preferences;
use crate::catalog::{Item, Mode, Page, preview};
use crate::icons::Icon;
use crate::system::{Manager, usage};
use iced::widget::{
    button, column, container, progress_bar, row, scrollable, space, stack, svg, text, text_input,
};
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
    warm: Color,
    edge: Color,
    highlight: Color,
    pressed: Color,
    error: Color,
}

impl App {
    pub(super) fn palette(&self) -> Palette {
        if self.light() {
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
                warm: color!(0xffecd4),
                edge: color!(0xe4b682),
                highlight: color!(0x803902),
                pressed: color!(0x703100),
                error: color!(0x9b2e2e),
            }
        } else {
            Palette {
                base: color!(0x17181c),
                ink: color!(0xf4f3ef),
                panel: color!(0x202126),
                card: color!(0x26282e),
                line: color!(0x393b42),
                hover: color!(0x33363e),
                sub: color!(0xb7bac4),
                muted: color!(0xa2a6b0),
                accent: color!(0xffb452),
                warm: color!(0x423529),
                edge: color!(0x63503b),
                highlight: color!(0xffc97e),
                pressed: color!(0xf29a39),
                error: color!(0xff978c),
            }
        }
    }
}

pub(super) const MONO: Font = Font::with_name("JetBrainsMono Nerd Font");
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

fn icon(page: Page) -> Icon {
    match page {
        Page::Overview => Icon::Gauge,
        Page::Apps => Icon::Apps,
        Page::Tweaks => Icon::Tweaks,
        Page::Updates => Icon::Refresh,
        Page::Storage => Icon::Disc,
        Page::Diagnostics => Icon::Wrench,
        Page::Settings => Icon::Settings,
    }
}

fn tag<'a>(p: Palette, name: impl Into<String>) -> Screen<'a> {
    container(text(name.into()).size(11).color(p.accent))
        .padding([3, 7])
        .style(move |_| container::Style {
            background: Some(p.warm.into()),
            border: frame(p.edge, 6.),
            ..Default::default()
        })
        .into()
}

#[derive(Clone, Copy)]
enum Kind {
    Plain,
    Soft,
    Active,
    Primary,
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
        let mut b = button(content)
            .padding(if wide { [8, 10] } else { [7, 10] })
            .on_press_maybe(enabled.then_some(Message::Activate(action)))
            .style(move |_, status| {
                let (bg, fg, edge) = match kind {
                    Kind::Plain => (Color::TRANSPARENT, p.sub, Color::TRANSPARENT),
                    Kind::Soft => (p.card, p.ink, p.line),
                    Kind::Active => (p.warm, p.accent, p.edge),
                    Kind::Primary => (p.accent, p.base, p.accent),
                };
                let (bg, fg) = match status {
                    button::Status::Hovered if matches!(kind, Kind::Primary) => {
                        (p.highlight, p.base)
                    }
                    button::Status::Pressed if matches!(kind, Kind::Primary) => (p.pressed, p.base),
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
            b = b.width(Fill)
        }
        b.into()
    }

    fn small<'a>(&self, action: Action, title: Id, glyph: Icon, kind: Kind) -> Screen<'a> {
        let p = self.palette();
        let color = match kind {
            Kind::Primary => p.base,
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
        for page in Page::ALL {
            if !self.collapsed {
                let group = match page {
                    Page::Overview => Some("System"),
                    Page::Apps => Some("Modules"),
                    Page::Storage => Some("Tools"),
                    _ => None,
                };
                if let Some(title) = group {
                    nav = nav.push(container(text(title).size(12).color(p.muted)).padding([6, 10]));
                }
            }
            let active = self.page == page && self.query.is_empty() && self.detail.is_none();
            let color = if active { p.accent } else { p.sub };
            let mut content = row![icon(page).view(17., color)]
                .spacing(10)
                .align_y(Center);
            if !self.collapsed {
                content = content.push(text(page.title()).size(14));
                let count = self
                    .items
                    .iter()
                    .filter(|i| i.page == page && self.queue.contains(&i.id))
                    .count();
                if count > 0 {
                    content = content
                        .push(space().width(Fill))
                        .push(text(count).size(12).color(p.accent))
                }
            }
            nav = nav.push(self.control(
                Action::Page(page),
                content,
                if active { Kind::Active } else { Kind::Plain },
                true,
            ));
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
            column![settings, theme].spacing(3).into()
        } else {
            row![settings, space().width(Fill), theme]
                .align_y(Center)
                .into()
        };
        container(column![viewport(nav), line(p), foot].spacing(8))
            .width(if self.collapsed { 60. } else { 229. })
            .height(Fill)
            .padding(10)
            .style(panel(p, p.panel))
            .into()
    }

    fn header(&self) -> Screen<'_> {
        let p = self.palette();
        let (section, title) = match &self.detail {
            Some(Detail::Review(review)) => ("Review", review.title),
            Some(Detail::Report { title, .. }) => ("Result", *title),
            None if !self.query.is_empty() => ("Search", "Results"),
            None => (
                match self.page {
                    Page::Overview => "System",
                    Page::Settings => "LinuxCraft",
                    Page::Storage | Page::Diagnostics => "Tools",
                    _ => "Modules",
                },
                self.page.title(),
            ),
        };
        let mut header = row![
            text(section).size(14).color(p.muted),
            text("/").color(p.muted).size(14),
            text(title).font(STRONG).size(19),
            space().width(Fill)
        ]
        .align_y(Center)
        .spacing(10);
        if self.detail.is_some() {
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
            header = header.push(self.small(Action::Refresh, "Refresh", Icon::Refresh, Kind::Soft));
        }
        container(header).center_y(62).padding([0, 20]).into()
    }

    fn overview(&self) -> Screen<'_> {
        let p = self.palette();
        let s = &self.system;
        let art = svg(svg::Handle::from_memory(
            include_bytes!("../../assets/range.svg").as_slice(),
        ))
        .width(420)
        .height(128);
        let hero = container(stack![
            container(art).align_right(Fill).height(128).clip(true),
            container(
                column![
                    text(&s.distro).size(26).font(STRONG),
                    text(format!("{}  /  {}", s.hostname, std::env::consts::ARCH))
                        .size(14)
                        .color(p.sub),
                    row![tag(p, s.desktop.clone()), tag(p, s.session.clone())].spacing(6)
                ]
                .spacing(6)
            )
            .padding([0, 18])
            .center_y(128)
        ])
        .style(panel(p, p.card))
        .clip(true);
        let meter = |title: Id, glyph: Icon, data: Option<(u64, u64)>| {
            let ratio =
                data.and_then(|(used, total)| (total > 0).then_some(used as f32 / total as f32));
            let mut content = column![
                row![
                    glyph.view(17., p.accent),
                    label(p, title),
                    space().width(Fill),
                    text(
                        ratio
                            .map(|r| format!("{:.0}%", 100. * r))
                            .unwrap_or_default()
                    )
                    .size(13)
                    .color(p.accent)
                ]
                .align_y(Center)
                .spacing(8),
                text(usage(data)).size(19).font(STRONG)
            ]
            .spacing(10);
            if let Some(value) = ratio {
                content = content.push(progress_bar(0.0..=1., value).length(Fill).girth(5).style(
                    move |_| progress_bar::Style {
                        background: p.line.into(),
                        bar: p.accent.into(),
                        border: Border {
                            radius: 3.into(),
                            ..Default::default()
                        },
                    },
                ));
            }
            container(content)
                .width(Fill)
                .padding(16)
                .style(panel(p, p.card))
        };
        let mut facts = column![].spacing(0);
        let packages = format!(
            "{}  /  {}",
            s.package_count(),
            s.manager.map_or("Unavailable", Manager::name)
        );
        for (i, (glyph, name, value)) in [
            (Icon::Layers, "Kernel", &s.kernel),
            (Icon::Gauge, "Processor", &s.cpu),
            (Icon::Clock, "Uptime", &s.uptime),
            (Icon::Apps, "Packages", &packages),
        ]
        .into_iter()
        .enumerate()
        {
            if i > 0 {
                facts = facts.push(line(p))
            }
            facts = facts.push(
                row![
                    glyph.view(16., p.muted),
                    text(name).size(14).color(p.sub).width(106),
                    text(value.clone())
                        .size(14)
                        .width(Fill)
                        .align_x(iced::Right)
                ]
                .spacing(10)
                .align_y(Center)
                .padding([12, 2]),
            );
        }
        let meters: Screen<'_> = if self.compact {
            column![
                meter("Memory", Icon::Layers, s.memory),
                meter("Root filesystem", Icon::Disc, s.disk)
            ]
            .spacing(12)
            .into()
        } else {
            row![
                meter("Memory", Icon::Layers, s.memory),
                meter("Root filesystem", Icon::Disc, s.disk)
            ]
            .spacing(12)
            .into()
        };
        column![
            hero,
            meters,
            row![
                label(p, "System details"),
                space().width(Fill),
                self.small(
                    Action::Copy,
                    if self.copied { "Copied" } else { "Copy report" },
                    Icon::Layers,
                    Kind::Soft
                )
            ]
            .align_y(Center),
            container(facts).padding([1, 15]).style(panel(p, p.card))
        ]
        .spacing(14)
        .into()
    }

    fn items(&self) -> Screen<'_> {
        let p = self.palette();
        let mut list = column![].spacing(10);
        let mut group = "";
        let mut rows = column![];
        let tasks = self.visible().map(|item| (item.group, self.item(item)));
        let tools = self.visible_tools().map(|(index, tool)| {
            let content = row![
                column![
                    text(&tool.title).size(14).color(p.ink),
                    text(&tool.detail).size(12).color(p.sub)
                ]
                .spacing(1)
                .width(Fill),
                text("Open").size(13).color(p.accent),
                Icon::Chevron.view(15., p.accent)
            ]
            .align_y(Center)
            .spacing(12);
            (
                tool.group,
                self.control(Action::Open(index), content, Kind::Plain, true),
            )
        });
        for (name, entry) in tasks.chain(tools) {
            if name != group {
                if !group.is_empty() {
                    list = list.push(container(rows).style(panel(p, p.card)).padding([1, 5]));
                    rows = column![];
                }
                group = name;
                list = list.push(label(p, group));
            } else {
                rows = rows.push(line(p));
            }
            rows = rows.push(entry);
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
        let list = list.push(container(rows).style(panel(p, p.card)).padding([1, 5]));
        if self.page == Page::Tweaks && self.query.is_empty() && self.filter == "Changed" {
            return column![
                text("Settings changed in this window. Review a setting to switch it again.")
                    .size(13)
                    .color(p.sub),
                list
            ]
            .spacing(10)
            .into();
        }
        list.into()
    }

    fn item<'a>(&self, item: &'a Item) -> Screen<'a> {
        let p = self.palette();
        let action = item_action(item);
        let chosen = self.queue.contains(&item.id);
        let mut content = row![].align_y(Center).spacing(12);
        if matches!(action, Action::Toggle(_)) {
            let check = if chosen || item.installed {
                Icon::Check
                    .view(14., if chosen { p.base } else { p.sub })
                    .into()
            } else {
                Screen::from(space())
            };
            content = content.push(
                container(check)
                    .center(17)
                    .style(move |_| container::Style {
                        background: chosen.then_some(p.accent.into()),
                        border: frame(if chosen { p.accent } else { p.muted }, 5.),
                        ..Default::default()
                    }),
            );
        }
        content = content.push(
            column![
                text(item.title).size(14).color(p.ink),
                text(&item.detail).size(12).color(p.sub)
            ]
            .spacing(1)
            .width(Fill),
        );
        if item.installed {
            content = content.push(text("Installed").size(12).color(p.sub))
        } else if !matches!(action, Action::Toggle(_)) {
            content = content
                .push(
                    text(if item.step.mode == Mode::Inspect {
                        "Inspect"
                    } else {
                        "Review"
                    })
                    .size(13)
                    .color(p.accent),
                )
                .push(Icon::Chevron.view(15., p.accent));
        }
        if item.installed {
            container(content).padding([8, 10]).into()
        } else {
            self.control(
                action,
                content,
                if chosen { Kind::Active } else { Kind::Plain },
                true,
            )
        }
    }

    fn detail<'a>(&self, detail: &'a Detail) -> Screen<'a> {
        let p = self.palette();
        let (note, body, color) = match detail {
            Detail::Review(review) => {
                let note = match review.steps[0].mode {
                    Mode::Interactive => {
                        "Review these commands in a terminal. You can cancel before anything runs."
                    }
                    Mode::Inspect => "This command reads system information.",
                    Mode::Tweak if review.steps[0].program == "hyprctl" => {
                        "This change lasts until Hyprland reloads its configuration. Run the toggle again to reverse it."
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
                (note, preview(&review.steps), p.sub)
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
        column![
            text(note).size(14).color(color),
            container(text(body).size(13).color(p.ink))
                .padding(16)
                .width(Fill)
                .style(panel(p, p.base))
        ]
        .spacing(12)
        .into()
    }

    fn footer(&self) -> Screen<'_> {
        let p = self.palette();
        let mut bar = row![].align_y(Center).spacing(10);
        if let Some(status) = self.busy {
            bar = bar.push(text(status).color(p.sub).size(13));
        } else if let Some(detail) = &self.detail {
            bar = bar
                .push(self.small(
                    Action::Copy,
                    if self.copied { "Copied" } else { "Copy" },
                    Icon::Layers,
                    Kind::Soft,
                ))
                .push(space().width(Fill));
            if let Detail::Review(review) = detail {
                let (title, glyph) = match review.steps[0].mode {
                    Mode::Interactive => ("Open terminal", Icon::Terminal),
                    Mode::Inspect => ("Run check", Icon::Play),
                    Mode::Tweak => ("Apply change", Icon::Check),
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
        container(bar).padding([12, 20]).width(Fill).into()
    }

    pub(super) fn view(&self) -> Screen<'_> {
        let p = self.palette();
        let mut panel_content = column![self.header(), line(p)];
        let body = if self.system.distro.is_empty() {
            space().into()
        } else if let Some(detail) = &self.detail {
            self.detail(detail)
        } else if self.page == Page::Overview && self.query.is_empty() {
            self.overview()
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
        if self.detail.is_none() && self.page != Page::Settings && self.query.is_empty() {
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
                    Page::Tweaks => "Review shows a command. Open launches a separate settings panel.",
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
        panel_content = panel_content
            .push(viewport(container(body).width(Fill).padding([18, 20])).id("content"));
        if self.busy.is_some() || self.detail.is_some() || !self.queue.is_empty() {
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
        container(layout)
            .style(move |_| container::background(p.base))
            .into()
    }
}
