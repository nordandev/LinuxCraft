// Made by Nordan
use super::{Action, App, Choice, Kind, Message, Palette, STRONG, Screen, frame};
use crate::gui::settings::Accent;
use iced::advanced::image::{Handle, Image, Renderer as _};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, layout, renderer};
use iced::widget::{column, container, row, space, text};
use iced::{
    Border, Center, Color, Element, Event, Fill, Length, Point, Rectangle, Renderer, Size, Theme,
    mouse, touch, window,
};
use std::sync::LazyLock;

pub(super) fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

fn hue_color(hue: f32, saturation: f32) -> Color {
    let channel = |offset: f32| {
        let k = (hue / 60. + offset).rem_euclid(6.);
        1. - saturation * k.min(4. - k).clamp(0., 1.)
    };
    Color::from_rgb(channel(5.), channel(3.), channel(1.))
}

impl Accent {
    fn color(self) -> Color {
        hue_color(self.hue as f32, self.saturation.min(100) as f32 / 100.)
    }
}

impl Palette {
    pub(super) fn apply_accent(&mut self, choice: Accent, light: bool) {
        let raw = choice.color();
        let contrast = |base: Color, toward: Color, ratio: f32| {
            let mut color = raw;
            for step in 1..=20 {
                if color.relative_contrast(base) >= ratio {
                    break;
                }
                color = mix(raw, toward, step as f32 / 20.);
            }
            color
        };
        let ink = if light { Color::BLACK } else { Color::WHITE };
        self.check = contrast(Color::BLACK, Color::WHITE, 5.);
        self.accent = contrast(self.panel, ink, 5.8);
        self.warm = mix(self.card, self.accent, 0.13);
        self.edge = mix(self.card, self.accent, 0.38);
        self.highlight = mix(self.accent, ink, 0.15);
        self.pressed = mix(self.check, Color::BLACK, 0.08);
    }
}

const SIZE: f32 = 156.;
const RADIUS: f32 = SIZE * 0.5 - 8.;

// Keep the spectrum in the renderer cache. Only the marker moves during a drag.
static SPECTRUM: LazyLock<Handle> = LazyLock::new(|| {
    const SIDE: u32 = 384;
    let radius = SIDE as f32 / 2.;
    let mut pixels = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let x = x as f32 + 0.5 - radius;
            let y = radius - y as f32 - 0.5;
            let distance = x.hypot(y);
            let mut color = hue_color(y.atan2(x).to_degrees(), (distance / radius).min(1.));
            color.a = (radius - distance).clamp(0., 1.);
            pixels.extend(color.into_rgba8());
        }
    }
    Handle::from_rgba(SIDE, SIDE, pixels)
});

struct Wheel(Accent);

impl Widget<Message, Theme, Renderer> for Wheel {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Wheel>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(false)
    }
    fn size(&self) -> Size<Length> {
        Size::new(SIZE.into(), SIZE.into())
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(SIZE, SIZE))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        let dragging = tree.state.downcast_mut::<bool>();
        match event {
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. })
            | Event::Window(window::Event::Unfocused) => {
                *dragging = false;
                return;
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                *dragging = !shell.is_event_captured()
                    && cursor
                        .position()
                        .is_some_and(|p| p.distance(layout.bounds().center()) <= RADIUS + 4.);
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. }) => (),
            _ => return,
        }
        if *dragging && let Some(point) = cursor.position() {
            let v = point - layout.bounds().center();
            let hue = (-v.y).atan2(v.x).to_degrees().rem_euclid(360.).round() as u16 % 360;
            let saturation = (v.x.hypot(v.y) / RADIUS * 100.).round().min(100.) as u8;
            let pick = Accent { hue, saturation };
            if self.0 != pick {
                shell.publish(Message::PickAccent(pick));
            }
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        _: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let center = layout.bounds().center();
        let bounds = Rectangle {
            x: center.x - RADIUS,
            y: center.y - RADIUS,
            width: 2. * RADIUS,
            height: 2. * RADIUS,
        };
        renderer.draw_image(Image::new(SPECTRUM.clone()), bounds, bounds);
        let angle = (self.0.hue as f32).to_radians();
        let radius = self.0.saturation.min(100) as f32 * RADIUS / 100.;
        let point = Point::new(
            center.x + radius * angle.cos(),
            center.y - radius * angle.sin(),
        );
        for (r, color) in [(8., Color::BLACK), (6.5, Color::WHITE)] {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: point.x - r,
                        y: point.y - r,
                        width: r * 2.,
                        height: r * 2.,
                    },
                    border: Border {
                        width: 2.,
                        ..frame(color, r)
                    },
                    ..Default::default()
                },
                self.0.color(),
            );
        }
    }
}

impl App {
    pub(super) fn accent_picker(&self) -> Screen<'_> {
        let p = self.palette();
        let current = self.accent_draft.unwrap_or(self.prefs.accent);
        let [r, g, b, _] = p.check.into_rgba8();
        let swatch = container(space().width(18).height(18)).style(move |_| container::Style {
            background: Some(p.check.into()),
            border: frame(p.edge, 6.),
            ..Default::default()
        });
        let button = |choice, title: &'static str, kind| {
            self.control(Action::Set(choice), text(title).size(12), kind, false)
        };
        let mut actions = row![button(Choice::DefaultAccent, "Default", Kind::Soft)].spacing(6);
        if self.accent_draft.is_some() {
            actions = actions
                .push(button(Choice::CancelAccent, "Cancel", Kind::Soft))
                .push(button(Choice::SaveAccent, "Save", Kind::Primary));
        }
        let controls = column![
            text("Accent color").size(14).color(p.ink),
            text("Drag the marker to preview a color, then select Save.")
                .size(12)
                .color(p.sub),
            row![
                swatch,
                text(format!("#{r:02X}{g:02X}{b:02X}"))
                    .size(13)
                    .font(STRONG)
                    .color(p.ink),
                text(if self.accent_draft.is_some() {
                    "Preview"
                } else {
                    "Saved"
                })
                .size(12)
                .color(p.sub)
            ]
            .spacing(8)
            .align_y(Center),
            actions.wrap()
        ]
        .spacing(10)
        .width(Fill);
        container(
            row![controls, Element::new(Wheel(current))]
                .spacing(12)
                .align_y(Center),
        )
        .padding([8, 0])
        .into()
    }
}
