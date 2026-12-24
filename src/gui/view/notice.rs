// Made by Nordan
use super::{Icon, Message, Palette, STRONG, Screen};
use crate::gui::inline::{Event, Notice};
use iced::widget::{button, column, container, opaque, row, scrollable, text};
use iced::{Border, Bottom, Center, Fill, Padding, Right, Shadow, Vector};

pub(super) fn view(p: Palette, notice: &Notice) -> Screen<'_> {
    let opacity = notice.visibility;
    let accent = if notice.failed { p.error } else { p.accent }.scale_alpha(opacity);
    let outline = if notice.failed { p.error } else { p.check }.scale_alpha(opacity);
    let sub = p.sub.scale_alpha(opacity);
    let ink = p.ink.scale_alpha(opacity);
    let action = |event, content: Screen<'static>| {
        button(super::button_content(content, 28.))
            .padding([0, 6])
            .on_press(Message::Notice(event))
            .style(move |_, status| button::Style {
                text_color: sub,
                background: (status != button::Status::Active)
                    .then_some(p.hover.scale_alpha(opacity).into()),
                border: iced::border::rounded(7),
                ..Default::default()
            })
    };
    let copy = row![
        Icon::Layers.view(14., sub),
        text(if notice.copied { "Copied" } else { "Copy" }).size(12)
    ]
    .spacing(5)
    .align_y(Center);
    let heading = row![
        text(notice.title)
            .width(Fill)
            .size(14)
            .font(STRONG)
            .color(accent),
        action(Event::Copy, copy.into()),
        action(Event::Dismiss, Icon::Close.view(16., sub).into())
    ]
    .align_y(Center)
    .spacing(4);
    let mut body = column![heading].spacing(5);
    if notice.long && !notice.expanded {
        let summary = notice.body.lines().take(3).collect::<Vec<_>>().join("\n");
        let preview: String = summary.chars().take(160).collect();
        body = body.push(text(format!("{}…", preview.trim_end())).size(13).color(ink));
    } else {
        body = body.push(
            container(scrollable(
                text(notice.body.as_str())
                    .size(13)
                    .color(ink)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            ))
            .max_height(240),
        );
    }
    if notice.long {
        body = body.push(action(
            Event::Expand,
            text(if notice.expanded {
                "Show less"
            } else {
                "Show full result"
            })
            .size(12)
            .color(p.accent.scale_alpha(opacity))
            .into(),
        ));
    }
    let card = container(body)
        .width(Fill)
        .max_width(450)
        .padding(Padding::new(14.).top(7.))
        .style(move |_| container::Style {
            background: Some(p.card.scale_alpha(opacity).into()),
            border: Border {
                color: outline,
                width: 2.,
                radius: 14.into(),
            },
            shadow: Shadow {
                color: iced::Color::BLACK.scale_alpha(0.22 * opacity),
                offset: Vector::new(0., 4.),
                blur_radius: 18.,
            },
            ..Default::default()
        });
    container(opaque(card))
        .width(Fill)
        .height(Fill)
        .align_x(Right)
        .align_y(Bottom)
        .padding(Padding::new(26.).bottom(10. + 16. * opacity))
        .into()
}
