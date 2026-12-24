// Made by Nordan
use super::{App, Center, Color, Fill, Palette, STRONG, Screen, color, panel};
use crate::system::{System, usage};
use iced::widget::{column, container, row, space, text};

const ARCH: &str = r#"                 /\
                /++\
               /++++\
              /oooooo\
             /oooooooo\
            /:..:oooooo\
           /oooooooossss\
          /osssssssssssss\
         /ssssssssssssssss\
        /ssssssssssssssso++\
       /ssssssso++ossssss+-.
      /ssssss+.    .+ssssssso\
     /sssssso        ossssssss\
    /sssssss:        :sssssssss\
   /sssssso+.        .+ossssssss\
  /ssso+:.              .:+osssss\
 /o+:-                      -:+oss\
/:.                              .:\"#;

const TUX: &str = r#"            .-========-.
          .+############+.
         +################+
        .### .-. ## .-. ###.
        :##: (o) :: (o) :##:
        +###.  .====.  .###+
       .####:  '----'  :####.
      /####'            '####\
     /####:              :####\
    +####/                \####+
   :####:                  :####:
   #####:                  :#####
   +##+-.                  .-+##+
  .-='   '=:.          .:='   '=-.
 /           \        /           \
 '===-.       :######:       .-==='
       '======-""""""-======'"#;

pub(in crate::gui) const SPIN_FRAMES: u16 = 180;
const WIDTH: usize = 36;

// Project each horizontal slice of the extruded ASCII mark. A depth buffer
// keeps the near face visible where the sides overlap it during the turn.
fn project(line: &str, sin: f32, cos: f32) -> String {
    let center = (WIDTH - 1) as f32 * 0.5;
    let mut pixels = [b' '; WIDTH];
    let mut depth = [f32::NEG_INFINITY; WIDTH];
    for (column, glyph) in line.bytes().enumerate().filter(|(_, c)| *c != b' ') {
        let x = column as f32 - center;
        for layer in -3_i32..=3 {
            let z = layer as f32;
            let screen = (center + x * cos + z * sin).round() as usize;
            let distance = z * cos - x * sin;
            if screen >= WIDTH || distance <= depth[screen] {
                continue;
            }
            depth[screen] = distance;
            pixels[screen] = if layer.abs() < 3 {
                b':'
            } else if cos < 0. {
                match glyph {
                    b'/' => b'\\',
                    b'\\' => b'/',
                    _ => glyph,
                }
            } else {
                glyph
            };
        }
    }
    String::from_utf8(pixels.to_vec()).expect("ASCII logo")
}

fn emblem(system: &System, width: f32, light: bool, p: Palette, frame: u16) -> Screen<'static> {
    let (art, top, bottom) = match (system.distro_id.as_str(), light) {
        ("arch", false) => (ARCH, color!(0x76daff), color!(0x3296ec)),
        ("arch", true) => (ARCH, color!(0x087ba8), color!(0x2053ae)),
        _ => (TUX, p.highlight, p.accent),
    };
    // JetBrains Mono uses a 0.6 em advance. Keep the 36-column drawing intact.
    let size = (width / 22.).floor();
    let mut logo = column![].width(size * WIDTH as f32 * 0.6);
    let (sin, cos) = (std::f32::consts::TAU * frame as f32 / SPIN_FRAMES as f32).sin_cos();
    let last = (art.lines().count() - 1) as f32;
    for (index, glyphs) in art.lines().enumerate() {
        let t = index as f32 / last;
        let mix = |start: f32, end: f32| start + (end - start) * t;
        let ink = Color::from_rgb(
            mix(top.r, bottom.r),
            mix(top.g, bottom.g),
            mix(top.b, bottom.b),
        );
        logo = logo.push(
            text(project(glyphs, sin, cos))
                .font(STRONG)
                .color(ink)
                .size(size)
                .line_height(text::LineHeight::Absolute((size + 1.).into()))
                .wrapping(text::Wrapping::None),
        );
    }
    container(logo).center_x(width).into()
}

fn swatches() -> Screen<'static> {
    let strip = |colors: [Color; 8]| {
        let mut blocks = row![];
        for color in colors {
            blocks = blocks.push(
                container(space().width(28).height(14))
                    .style(move |_| container::background(color)),
            );
        }
        blocks
    };
    column![
        strip([
            color!(0x393e4b),
            color!(0xd86470),
            color!(0x87b56a),
            color!(0xe3ab53),
            color!(0x5888d0),
            color!(0xa77bcb),
            color!(0x53afba),
            color!(0xbac1ca)
        ]),
        strip([
            color!(0x656e80),
            color!(0xff8994),
            color!(0xafe18a),
            color!(0xffd385),
            color!(0x83b4ff),
            color!(0xd0a6f5),
            color!(0x85e2ec),
            color!(0xe6eaf0)
        ])
    ]
    .into()
}

fn cpu_label(model: &str) -> String {
    model
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace(" CPU @ ", " @ ")
}

fn facts(s: &System, p: Palette, compact: bool) -> Screen<'static> {
    let title = match (s.user.is_empty(), s.hostname.is_empty()) {
        (false, false) => format!("{}@{}", s.user, s.hostname),
        (_, false) => s.hostname.clone(),
        (false, _) => s.user.clone(),
        _ => "Linux".into(),
    };
    let size = if compact { 14 } else { 16 };
    let underline = "-".repeat(title.chars().count().clamp(4, 24));
    let mut info = column![
        text(title)
            .font(STRONG)
            .color(p.accent)
            .size(size + 4)
            .wrapping(text::Wrapping::WordOrGlyph),
        text(underline).size(size + 4).color(p.muted)
    ]
    .width(Fill);
    let mut fields = column![].spacing(if compact { 5 } else { 8 });
    let os = format!("{} {}", s.distro, std::env::consts::ARCH);
    let cpu = cpu_label(&s.cpu);
    let packages = match s.manager {
        Some(manager) => format!("{} ({})", s.package_count(), manager.name()),
        None => s.package_count(),
    };
    for (name, value) in [
        ("OS", os.as_str()),
        ("Host", &s.model),
        ("Kernel", &s.kernel),
        ("Uptime", &s.uptime),
        ("Packages", &packages),
        ("Shell", &s.shell),
        ("Desktop", &s.desktop),
        ("Session", &s.session),
        ("CPU", &cpu),
        ("Memory", &usage_label(s.memory)),
        ("Disk (/)", &usage_label(s.disk)),
    ] {
        if value.trim().is_empty() {
            continue;
        }
        fields = fields.push(
            row![
                text(format!("{name}:"))
                    .size(size)
                    .color(p.accent)
                    .font(STRONG)
                    .width(size as f32 * 6.),
                text(value.to_owned())
                    .size(size)
                    .width(Fill)
                    .wrapping(text::Wrapping::WordOrGlyph)
            ]
            .spacing(6),
        );
    }
    info = info
        .push(space().height(4))
        .push(fields)
        .push(space().height(20))
        .push(swatches());
    info.into()
}

fn usage_label(data: Option<(u64, u64)>) -> String {
    match data {
        Some((used, total)) if total > 0 && used <= total => format!(
            "{} ({:.0}%)",
            usage(data),
            used as f64 * 100. / total as f64
        ),
        _ => "Unavailable".into(),
    }
}

impl App {
    pub(super) fn overview(&self) -> Screen<'_> {
        let p = self.palette();
        let width = self.window_width - self.sidebar_width();
        let compact = width < 790.;
        let padding = if compact { 18. } else { 28. };
        let logo_width = ((width - 100.) * 0.41).clamp(154., 330.);
        let frame = if self.rotate_logo() {
            self.logo_frame
        } else {
            0
        };
        let summary = row![
            emblem(&self.system, logo_width, self.light(), p, frame),
            facts(&self.system, p, compact),
        ]
        .spacing(if compact { 18 } else { 36 })
        .align_y(Center);
        container(
            container(summary)
                .width(Fill)
                .padding(padding)
                .max_width(1000)
                .style(panel(p, p.card)),
        )
        .center_x(Fill)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_labels_include_usage_and_handle_missing_totals() {
        assert_eq!(usage_label(Some((1048576, 4194304))), "1.0 / 4.0 GiB (25%)");
        assert_eq!(usage_label(None), "Unavailable");
        assert_eq!(usage_label(Some((0, 0))), "Unavailable");
    }

    #[test]
    fn turning_preserves_the_front_and_has_a_narrow_solid_edge() {
        for art in [ARCH, TUX] {
            for line in art.lines() {
                assert_eq!(project(line, 0., 1.).trim_end(), line);
                let side = project(line, 1., 0.);
                assert_eq!(side.trim().len(), 7);
                assert!(!side.trim().contains(' '));
                assert_eq!(project(line, 0., -1.).len(), WIDTH);
            }
        }
    }

    #[test]
    fn cpu_label_keeps_the_model_and_frequency() {
        assert_eq!(
            cpu_label("Intel(R) Core(TM) i5-9400F CPU @ 2.90GHz"),
            "Intel Core i5-9400F @ 2.90GHz"
        );
        assert_eq!(cpu_label("AMD Ryzen 7 7700X"), "AMD Ryzen 7 7700X");
    }
}
