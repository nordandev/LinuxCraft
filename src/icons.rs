// Made by Nordan
//! Monochrome stroke icons on a 24 unit grid with a 1.5 stroke, drawn in the
//! style of Lucide. See assets/LUCIDE-LICENSE.txt.

use iced::widget::{Svg, svg};
use iced::{Color, Length};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Apps,
    Tweaks,
    Wrench,
    Refresh,
    History,
    Disc,
    Pause,
    Gauge,
    Search,
    Eye,
    Close,
    Check,
    Undo,
    Play,
    Terminal,
    Layers,
    PanelClose,
    Settings,
    Sun,
    Moon,
    PanelOpen,
}

impl Icon {
    fn body(self) -> &'static str {
        match self {
            Self::Apps => {
                r#"<rect x="3.75" y="3.75" width="7" height="7" rx="1.5"/><rect x="13.25" y="3.75" width="7" height="7" rx="1.5"/><rect x="3.75" y="13.25" width="7" height="7" rx="1.5"/><rect x="13.25" y="13.25" width="7" height="7" rx="1.5"/>"#
            }
            Self::Tweaks => {
                r#"<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2.25"/><circle cx="9" cy="17" r="2.25"/>"#
            }
            Self::Wrench => {
                r#"<path d="M14.7 6.3a4 4 0 0 1 5.1-1l-3 3 1.9 1.9 3-3a4 4 0 0 1-5.4 5.4L8.6 20.3a2 2 0 0 1-2.9-2.9l7.7-7.7a4 4 0 0 1 1.3-3.4z"/>"#
            }
            Self::History => r#"<path d="M3 11a9 9 0 1 1 2.7 7.4M3 5v6h6M12 7v5l3 2"/>"#,
            Self::Refresh => {
                r#"<path d="M20 11a8 8 0 0 0-14.3-4L4 9"/><path d="M4 4v5h5"/><path d="M4 13a8 8 0 0 0 14.3 4L20 15"/><path d="M20 20v-5h-5"/>"#
            }
            Self::Disc => r#"<circle cx="12" cy="12" r="8.25"/><circle cx="12" cy="12" r="2.25"/>"#,
            Self::Pause => r#"<path d="M8 5v14M16 5v14"/>"#,
            Self::Gauge => {
                r#"<path d="M4.5 18a8.25 8.25 0 1 1 15 0"/><path d="M12 14l4-4.5"/><circle cx="12" cy="14" r="1.25"/>"#
            }
            Self::Search => {
                r#"<circle cx="10.75" cy="10.75" r="6.5"/><path d="M15.5 15.5 20 20"/>"#
            }
            Self::Eye => {
                r#"<path d="M2.75 12S6 5.75 12 5.75 21.25 12 21.25 12 18 18.25 12 18.25 2.75 12 2.75 12z"/><circle cx="12" cy="12" r="2.75"/>"#
            }
            Self::Close => r#"<path d="M6 6l12 12M18 6 6 18"/>"#,
            Self::Check => r#"<path stroke-width="3.2" d="M4.5 12.5l5 5L20 6.5"/>"#,
            Self::Undo => {
                r#"<path d="M9 5 4.5 9.5 9 14"/><path d="M4.5 9.5H14a5.5 5.5 0 0 1 0 11H9"/>"#
            }
            Self::Play => r#"<path d="M7.5 4.75v14.5L19 12 7.5 4.75z"/>"#,
            Self::Terminal => {
                r#"<rect x="3.25" y="4.75" width="17.5" height="14.5" rx="2"/><path d="M7 9.5l3 2.5-3 2.5M12.5 15h4.5"/>"#
            }
            Self::Layers => {
                r#"<path d="M12 3.75 3.75 8 12 12.25 20.25 8 12 3.75z"/><path d="M3.75 12 12 16.25 20.25 12"/><path d="M3.75 16 12 20.25 20.25 16"/>"#
            }
            Self::PanelClose => r#"<path d="M11.5 7 6.5 12l5 5M18 7l-5 5 5 5"/>"#,
            Self::Settings => {
                r#"<path d="m9.5 3 .6-1h3.8l.6 2 2.2 1.3 2-.4 2 3.4-1.4 1.6v3.8l1.4 1.6-2 3.4-2-.4-2.2 1.3-.6 2h-3.8l-.6-2-2.2-1.3-2 .4-2-3.4 1.4-1.6V9.9L3.3 8.3l2-3.4 2 .4L9.5 4Z"/><circle cx="12" cy="12" r="3.3"/>"#
            }
            Self::Sun => {
                r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5"/>"#
            }
            Self::Moon => r#"<path d="M20.5 14A9 9 0 0 1 10 3.5 9 9 0 1 0 20.5 14Z"/>"#,
            Self::PanelOpen => r#"<path d="M12.5 7l5 5-5 5M6 7l5 5-5 5"/>"#,
        }
    }

    fn document(self) -> Vec<u8> {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">{}</svg>"#,
            self.body()
        )
        .into_bytes()
    }

    pub fn view<'a>(self, size: f32, color: Color) -> Svg<'a> {
        // Reuse the SVG bytes and their renderer cache key across rows and frames.
        use std::sync::OnceLock;
        const COUNT: usize = Icon::PanelOpen as usize + 1;
        static HANDLES: [OnceLock<svg::Handle>; COUNT] = [const { OnceLock::new() }; COUNT];
        let handle =
            HANDLES[self as usize].get_or_init(|| svg::Handle::from_memory(self.document()));
        svg(handle.clone())
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .style(move |_, _| svg::Style { color: Some(color) })
    }
}
