// Made by Nordan
use super::{Action, App, Icon, Kind, STRONG, Screen, frame, line, panel};
use crate::gui::{history, time_machine::Command};
use iced::{
    Center, Color, Fill,
    widget::{column, container, opaque, row, scrollable, space, text},
};

fn state(on: bool) -> &'static str {
    if on { "On" } else { "Off" }
}

impl App {
    pub(in crate::gui) fn time_controls(&self) -> Vec<Action> {
        let log = &self.machine.log;
        let mut actions = Vec::new();
        if !log.drift(&self.items).is_empty() {
            actions.push(Action::Time(Command::Repair));
        }
        for (start, changes) in log.sessions().rev() {
            actions.push(Action::Time(Command::Expand(start)));
            if changes.iter().any(|c| !c.undone) {
                actions.push(Action::Time(Command::Rollback(start)));
            }
            if self.machine.expanded == Some(start) {
                for (offset, change) in changes.iter().enumerate().rev() {
                    if !change.undone && change.item(&self.items).is_some() {
                        actions.push(Action::Time(Command::Undo(start + offset)));
                    }
                }
            }
        }
        actions.push(Action::Time(Command::Export));
        actions
    }

    pub(super) fn timeline(&self) -> Screen<'_> {
        let p = self.palette();
        let log = &self.machine.log;
        let mut body = column![].spacing(12);
        if let Some(error) = &self.machine.error {
            body = body.push(
                text(format!("Time Machine unavailable. {error}"))
                    .size(13)
                    .color(p.error),
            );
        }
        let drift = log.drift(&self.items);
        if !drift.is_empty() {
            let mut rows = column![
                row![
                    text("Configuration drift")
                        .size(14)
                        .font(STRONG)
                        .color(p.accent)
                        .width(Fill),
                    self.small(
                        Action::Time(Command::Repair),
                        "Re-apply",
                        Icon::Refresh,
                        Kind::Active
                    ),
                ]
                .align_y(Center)
            ]
            .spacing(10);
            for index in drift {
                let c = &log.changes[index];
                rows = rows.push(
                    row![
                        text(&c.title).size(13).color(p.ink).width(Fill),
                        text(format!(
                            "Saved {}   Current {}",
                            state(!c.before),
                            state(c.before)
                        ))
                        .size(12)
                        .color(p.sub)
                    ]
                    .spacing(10)
                    .align_y(Center),
                );
            }
            body = body.push(container(rows).padding(14).style(panel(p, p.card)));
        }
        body = body.push(text("Snapshot timeline").size(14).font(STRONG).color(p.ink));
        if log.changes.is_empty() {
            body = body.push(container(row![
                Icon::History.view(22., p.sub),
                text("No changes recorded. Change a switch in Desktop tweaks to start a session.").size(13).color(p.sub)
            ].align_y(Center).spacing(12)).width(Fill).padding(18).style(panel(p,p.card)));
        }
        for (start, changes) in log.sessions().rev() {
            let first = &changes[0];
            let active = changes.iter().filter(|c| !c.undone).count();
            let expanded = self.machine.expanded == Some(start);
            let name = if first.repair {
                "Re-applied settings"
            } else {
                "Desktop tweaks"
            };
            let status = if active == 0 {
                "Rolled back"
            } else if changes.iter().any(|c| !c.undone && !c.verified) {
                "Needs review"
            } else if active < changes.len() {
                "Partly rolled back"
            } else {
                "Saved"
            };
            let mut header = row![
                column![
                    text(format!("{name}  /  {status}"))
                        .size(14)
                        .font(STRONG)
                        .color(p.ink),
                    text(format!(
                        "{}   Changes {}",
                        history::stamp(first.time),
                        changes.len()
                    ))
                    .size(12)
                    .color(p.sub)
                ]
                .width(Fill)
                .spacing(3),
                self.control(
                    Action::Time(Command::Expand(start)),
                    text(if expanded { "Hide" } else { "Show" }).size(12),
                    Kind::Soft,
                    false
                )
            ]
            .spacing(8)
            .align_y(Center);
            if active > 0 {
                header = header.push(self.small(
                    Action::Time(Command::Rollback(start)),
                    "Roll back",
                    Icon::Undo,
                    Kind::Active,
                ));
            }
            let mut card = column![container(header).padding([12, 10])];
            if expanded {
                for (offset, c) in changes.iter().enumerate().rev() {
                    let current = c.item(&self.items).and_then(|i| i.switch_state());
                    let info = format!(
                        "Before {}   {} {}   Current {}",
                        state(c.before),
                        if c.verified { "After" } else { "Requested" },
                        state(!c.before),
                        current.map_or("Unavailable", state)
                    );
                    let mut change = row![
                        column![
                            text(&c.title).size(13).color(p.ink),
                            text(info).size(12).color(p.sub)
                        ]
                        .spacing(3)
                        .width(Fill)
                    ]
                    .align_y(Center)
                    .spacing(10);
                    if c.undone {
                        change = change.push(text("Undone").size(12).color(p.muted));
                    } else if current.is_some() {
                        change = change.push(self.small(
                            Action::Time(Command::Undo(start + offset)),
                            "Undo",
                            Icon::Undo,
                            Kind::Soft,
                        ));
                    }
                    card = card.push(line(p)).push(container(change).padding([10, 10]));
                }
            }
            body = body.push(container(card).width(Fill).style(panel(p, p.card)));
        }
        let export = if cfg!(windows) {
            "Copy sample report"
        } else {
            "Export environment report"
        };
        body = body.push(self.small(
            Action::Time(Command::Export),
            export,
            Icon::Layers,
            Kind::Soft,
        ));
        body.into()
    }

    pub(super) fn restore_dialog(&self, command: Command) -> Screen<'_> {
        let p = self.palette();
        let repair = command == Command::Repair;
        let label = match command {
            Command::Repair => "Re-apply",
            Command::Undo(_) => "Undo",
            _ => "Roll back",
        };
        let note = if repair {
            "Restore the saved values below. Time Machine will save the current values in a new session."
        } else {
            "Restore these values and undo later changes to the same switches. Other settings will stay as they are."
        };
        let mut rows = column![].spacing(9);
        for index in self.machine.log.targets(command, &self.items) {
            let c = &self.machine.log.changes[index];
            let value = c
                .item(&self.items)
                .and_then(|i| i.switch_state())
                .map_or_else(
                    || "Unavailable".to_owned(),
                    |on| format!("{}  ->  {}", state(on), state(c.before ^ repair)),
                );
            rows = rows.push(
                row![
                    text(&c.title).size(13).width(Fill),
                    text(value).size(13).color(p.accent)
                ]
                .spacing(10),
            );
        }
        let buttons = if let Some(status) = self.busy {
            row![text(status).size(13).color(p.sub)]
        } else {
            row![
                space().width(Fill),
                self.control(Action::Back, text("Cancel").size(13), Kind::Soft, false),
                self.control(
                    Action::Apply,
                    text(label).size(13).font(STRONG),
                    Kind::Primary,
                    false
                )
            ]
            .spacing(8)
        };
        let card = container(
            column![
                row![
                    Icon::History.view(20., p.accent),
                    text("Time Machine").size(17).font(STRONG)
                ]
                .align_y(Center)
                .spacing(9),
                text(note).size(13).color(p.sub),
                container(scrollable(rows.width(Fill))).max_height(210),
                buttons
            ]
            .spacing(16),
        )
        .width(Fill)
        .max_width(510)
        .padding(22)
        .style(move |_| container::Style {
            background: Some(p.card.into()),
            border: frame(p.edge, 14.),
            ..Default::default()
        });
        opaque(
            container(card)
                .center(Fill)
                .style(|_| container::background(Color::BLACK.scale_alpha(0.52))),
        )
    }
}
