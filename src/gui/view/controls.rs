// Made by Nordan
use super::{Action, Message, Palette, Screen};
use iced::advanced::image::{Image, Renderer as _};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, layout, renderer};
use iced::widget::image::{FilterMethod, Handle};
use iced::{
    Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, color, mouse, widget::image,
    window,
};
use std::cell::RefCell;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Track(bool),
    Thumb,
    Empty,
    Selected,
    Installed,
}

// Keep one texture per state, shared across every row.
type Texture = (Shape, Color, Color, Handle);
thread_local! {
    static TEXTURES: RefCell<Vec<Texture>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn switch(p: Palette, action: Action, on: bool, motion: bool) -> Screen<'static> {
    Element::new(Switch {
        action,
        on,
        motion,
        accent: p.check,
    })
}

struct Switch {
    action: Action,
    on: bool,
    motion: bool,
    accent: Color,
}

struct Slide {
    action: Action,
    position: f32,
    velocity: f32,
    last: Option<Instant>,
}

impl Slide {
    fn advance(&mut self, target: f32, now: Instant) -> bool {
        let offset = self.position - target;
        if offset.abs() < 0.001 && self.velocity.abs() < 0.05 {
            self.position = target;
            self.velocity = 0.;
            self.last = None;
            return false;
        }

        // A critically damped spring preserves position and velocity on a second click.
        let dt = self
            .last
            .map_or(0., |last| now.saturating_duration_since(last).as_secs_f32());
        let rate = 32.;
        let decay = (-rate * dt).exp();
        let speed = self.velocity + rate * offset;
        self.position = target + (offset + speed * dt) * decay;
        self.velocity = (self.velocity - rate * speed * dt) * decay;
        self.last = Some(now);
        true
    }
}

pub(super) const ROW_HEIGHT: f32 = 35.;
pub(super) const GAP: f32 = 4.;

pub(super) fn indicator(p: Palette, group: Action, index: usize, motion: bool) -> Screen<'static> {
    Element::new(Indicator {
        p,
        group,
        target: index as f32,
        motion,
    })
}

struct Indicator {
    p: Palette,
    group: Action,
    target: f32,
    motion: bool,
}

impl Indicator {
    fn resting(&self) -> Slide {
        Slide {
            action: self.group,
            position: self.target,
            velocity: 0.,
            last: None,
        }
    }
}

impl Widget<Message, Theme, Renderer> for Indicator {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Indicator>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(self.resting())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return;
        };
        let slide = tree.state.downcast_mut::<Slide>();
        if !self.motion || slide.action != self.group {
            *slide = self.resting();
        } else if slide.advance(self.target, *now) {
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let slide = tree.state.downcast_ref::<Slide>();
        let mut bounds = layout.bounds();
        bounds.y += slide.position * (ROW_HEIGHT + GAP);
        bounds.height = ROW_HEIGHT;
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: super::frame(self.p.edge, 8.),
                ..Default::default()
            },
            self.p.warm,
        );
    }
}

impl Switch {
    fn resting(&self) -> Slide {
        Slide {
            action: self.action,
            position: f32::from(self.on),
            velocity: 0.,
            last: None,
        }
    }
}

impl Widget<Message, Theme, Renderer> for Switch {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Slide>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(self.resting())
    }

    fn size(&self) -> Size<Length> {
        Size::new(44.into(), 24.into())
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(44., 24.))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return;
        };
        let slide = tree.state.downcast_mut::<Slide>();
        let target = f32::from(self.on);
        if slide.action != self.action || !self.motion {
            *slide = self.resting();
            return;
        }
        if slide.advance(target, *now) {
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if !bounds.intersects(viewport) {
            return;
        }
        let slide = tree.state.downcast_ref::<Slide>();
        let t = if self.motion && slide.action == self.action {
            slide.position.clamp(0., 1.)
        } else {
            f32::from(self.on)
        };
        let draw = |shape, color| Image::new(texture(shape, color, color)).snap(false);
        if t < 1. {
            renderer.draw_image(draw(Shape::Track(false), color!(0xa2a6b0)), bounds, bounds);
        }
        if t > 0. {
            renderer.draw_image(
                draw(Shape::Track(true), self.accent).opacity(t),
                bounds,
                bounds,
            );
        }
        let thumb = Rectangle {
            x: bounds.x + 2. + 20. * t,
            y: bounds.y + 2.,
            width: 20.,
            height: 20.,
        };
        renderer.draw_image(draw(Shape::Thumb, color!(0x242326)), thumb, bounds);
    }
}

pub(super) fn checkbox(p: Palette, chosen: bool, installed: bool) -> Screen<'static> {
    let (shape, fill) = if chosen {
        (Shape::Selected, p.check)
    } else if installed {
        (Shape::Installed, color!(0xb7bac4))
    } else {
        (Shape::Empty, p.muted)
    };
    image(texture(shape, fill, Color::BLACK))
        .filter_method(FilterMethod::Linear)
        .width(18)
        .height(18)
        .into()
}

fn distances(shape: Shape, x: f32, y: f32) -> (f32, f32) {
    if let Shape::Track(_) = shape {
        let track = (x - x.clamp(12., 32.)).hypot(y - 12.) - 11.5;
        return (track, 1.);
    }
    if shape == Shape::Thumb {
        return ((x - 10.).hypot(y - 10.) - 9., 1.);
    }
    let edge = (x - x.clamp(6., 12.)).hypot(y - y.clamp(6., 12.)) - 5.5;
    if shape == Shape::Empty {
        return (edge.max(-edge - 1.2), 1.);
    }
    let segment = |ax: f32, ay: f32, dx: f32, dy: f32| {
        let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
        (x - ax - t * dx).hypot(y - ay - t * dy)
    };
    let tick = segment(4.5, 9.2, 3., 3.).min(segment(7.5, 12.2, 6., -6.4));
    (edge, tick - 1.05)
}

fn texture(shape: Shape, fill: Color, ink: Color) -> Handle {
    let (width, height) = match shape {
        Shape::Track(_) => (44, 24),
        Shape::Thumb => (20, 20),
        _ => (18, 18),
    };
    TEXTURES.with_borrow_mut(|cache| {
        if let Some((_, _, _, handle)) =
            cache.iter().find(|t| (t.0, t.1, t.2) == (shape, fill, ink))
        {
            return handle.clone();
        }
        // Two texels per logical pixel keep the contour smooth at fractional DPI.
        let mut pixels = Vec::with_capacity((width * height * 16) as usize);
        for y in 0..height * 2 {
            for x in 0..width * 2 {
                let (outer, inner) = distances(shape, x as f32 * 0.5 + 0.25, y as f32 * 0.5 + 0.25);
                let coverage = |distance: f32| (0.5 - distance / 1.25).clamp(0., 1.);
                let t = coverage(inner);
                let color = Color::from_rgba(
                    fill.r + (ink.r - fill.r) * t,
                    fill.g + (ink.g - fill.g) * t,
                    fill.b + (ink.b - fill.b) * t,
                    coverage(outer),
                );
                pixels.extend(color.into_rgba8());
            }
        }
        let handle = Handle::from_rgba(width * 2, height * 2, pixels);
        cache.retain(|entry| entry.0 != shape);
        cache.push((shape, fill, ink, handle.clone()));
        handle
    })
}
