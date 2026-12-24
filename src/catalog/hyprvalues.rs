// Made by Nordan
use super::{Item, Mode, Page, Step};
use std::process::Command;

type Name = &'static str;
type Preset = (Name, Name, Name);

// Option key, then task ID, title and value for each preset. Opacity uses a 0 to 1 scale.
#[rustfmt::skip]
const PRESETS: &[(Name, &[Preset])] = &[
    ("general:gaps_in", &[
        ("gaps-in-0", "Gaps between windows: none", "0"),
        ("gaps-in-5", "Gaps between windows: 5 px", "5"),
        ("gaps-in-10", "Gaps between windows: 10 px", "10"),
    ]),
    ("general:gaps_out", &[
        ("gaps-out-0", "Gaps at screen edges: none", "0"),
        ("gaps-out-10", "Gaps at screen edges: 10 px", "10"),
        ("gaps-out-20", "Gaps at screen edges: 20 px", "20"),
    ]),
    ("general:border_size", &[
        ("border-0", "Window borders: none", "0"),
        ("border-1", "Window borders: 1 px", "1"),
        ("border-2", "Window borders: 2 px", "2"),
        ("border-3", "Window borders: 3 px", "3"),
    ]),
    ("decoration:rounding", &[
        ("rounding-0", "Corner radius: none", "0"),
        ("rounding-5", "Corner radius: 5 px", "5"),
        ("rounding-10", "Corner radius: 10 px", "10"),
        ("rounding-15", "Corner radius: 15 px", "15"),
    ]),
    ("decoration:active_opacity", &[
        ("active-opacity-100", "Active window opacity: 100%", "1"),
        ("active-opacity-95", "Active window opacity: 95%", "0.95"),
        ("active-opacity-90", "Active window opacity: 90%", "0.9"),
    ]),
    ("decoration:inactive_opacity", &[
        ("inactive-opacity-100", "Inactive window opacity: 100%", "1"),
        ("inactive-opacity-90", "Inactive window opacity: 90%", "0.9"),
        ("inactive-opacity-80", "Inactive window opacity: 80%", "0.8"),
    ]),
];

// Gaps have one value per side. Newer versions also allow a radius per corner.
fn parse(output: &str) -> Option<Vec<f64>> {
    let (kind, values) = output.lines().next()?.trim().split_once(": ")?;
    if !matches!(
        kind,
        "int" | "float" | "custom type" | "css gap data" | "corners"
    ) {
        return None;
    }
    let values: Vec<f64> = values
        .split_whitespace()
        .map(|value| value.parse::<f64>().ok().filter(|n| n.is_finite()))
        .collect::<Option<_>>()?;
    matches!(values.len(), 1 | 4).then_some(values)
}

fn read(key: &str) -> Option<Vec<f64>> {
    let output = Command::new("hyprctl")
        .args(["getoption", key])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse(&String::from_utf8_lossy(&output.stdout))
}

fn equals(values: &[f64], expected: f64) -> bool {
    !values.is_empty() && values.iter().all(|&value| (value - expected).abs() < 0.001)
}

fn display(key: &str, values: &[f64]) -> String {
    let opacity = key.ends_with("_opacity");
    let shown = if equals(values, values[0]) {
        &values[..1]
    } else {
        values
    };
    let numbers: Vec<_> = shown
        .iter()
        .map(|&value| {
            if opacity {
                (value * 100.0).round().to_string()
            } else {
                value.to_string()
            }
        })
        .collect();
    format!("{}{}", numbers.join(" "), if opacity { "%" } else { " px" })
}

fn add_with(items: &mut Vec<Item>, method: &'static str, read: impl Fn(&str) -> Option<Vec<f64>>) {
    for &(key, presets) in PRESETS {
        let Some(current) = read(key) else {
            continue;
        };
        for &(id, title, value) in presets {
            items.push(Item {
                id,
                title,
                page: Page::Tweaks,
                group: "Hyprland appearance",
                installed: false,
                detail: format!("Current: {}", display(key, &current)),
                step: Step {
                    mode: Mode::Tweak,
                    program: "hyprctl",
                    args: vec![method, key, value],
                },
            });
        }
    }
}

pub(super) fn add(items: &mut Vec<Item>, method: &'static str) {
    add_with(items, method, read);
}

fn verify_with(
    key: &str,
    expected: &str,
    read: impl Fn(&str) -> Option<Vec<f64>>,
) -> Result<String, String> {
    let target = PRESETS
        .iter()
        .find(|(name, _)| *name == key)
        .and_then(|(_, presets)| presets.iter().find(|(_, _, value)| *value == expected))
        .and_then(|(_, _, value)| value.parse::<f64>().ok())
        .ok_or("Unknown desktop setting.")?;
    let shown = display(key, &[target]);
    match read(key) {
        Some(values) if equals(&values, target) => {
            Ok(format!("Setting verified. The current value is {shown}."))
        }
        Some(values) => Err(format!(
            "Could not verify {key}. Expected {shown}, found {}.",
            display(key, &values)
        )),
        None => Err(format!("Could not read {key} after the change.")),
    }
}

pub(super) fn verify(key: &str, expected: &str) -> Result<String, String> {
    verify_with(key, expected, read)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_known_output_format() {
        for (output, expected) in [
            ("int: 10\nset: true", vec![10.0]),
            ("float: 0.950000\nset: false", vec![0.95]),
            ("custom type: 5 5 5 5\nset: true", vec![5.0; 4]),
            (
                "css gap data: 5 10 5 10\nset: true",
                vec![5.0, 10.0, 5.0, 10.0],
            ),
            ("corners: 1 2 3 4\nset: true", vec![1.0, 2.0, 3.0, 4.0]),
        ] {
            assert_eq!(parse(output), Some(expected), "{output}");
        }
        for output in [
            "",
            "no such option",
            "bool: true",
            "str: 5",
            "int: ",
            "int: five",
            "float: nan",
            "custom type: 5 5",
        ] {
            assert_eq!(parse(output), None, "{output}");
        }
    }

    #[test]
    fn shows_mixed_values_and_percentages() {
        assert_eq!(display("general:gaps_in", &[5.0; 4]), "5 px");
        assert_eq!(
            display("general:gaps_in", &[5.0, 10.0, 5.0, 10.0]),
            "5 10 5 10 px"
        );
        assert_eq!(display("decoration:active_opacity", &[0.95]), "95%");
    }

    #[test]
    fn presets_are_unique_and_within_safe_limits() {
        let mut ids = std::collections::HashSet::new();
        for (key, presets) in PRESETS {
            let limits = match *key {
                "general:gaps_in" | "general:gaps_out" => 0.0..=20.0,
                "general:border_size" => 0.0..=5.0,
                "decoration:rounding" => 0.0..=20.0,
                "decoration:active_opacity" | "decoration:inactive_opacity" => 0.8..=1.0,
                _ => panic!("No limits for {key}"),
            };
            for (id, title, value) in *presets {
                let number: f64 = value.parse().unwrap();
                assert!(ids.insert(*id), "{id}");
                assert!(limits.contains(&number), "{id}");
                let shown = display(key, &[number]);
                let label = if shown == "0 px" { "none" } else { &shown };
                assert!(title.ends_with(&format!(": {label}")), "{title}");
            }
        }
    }

    #[test]
    fn builds_steps_and_skips_unavailable_options() {
        for method in ["eval", "keyword"] {
            let mut items = Vec::new();
            add_with(&mut items, method, |key| {
                (key == "general:gaps_in").then(|| vec![5.0; 4])
            });
            assert_eq!(items.len(), 3);
            for item in &items {
                assert_eq!(item.detail, "Current: 5 px");
                assert_eq!(item.step.mode, Mode::Tweak);
                assert_eq!(item.step.program, "hyprctl");
            }
            assert_eq!(items[2].step.args, [method, "general:gaps_in", "10"]);
        }
    }

    #[test]
    fn verifies_all_sides_and_rejects_unknown_values() {
        let gaps = |values: [f64; 4]| move |_: &str| Some(values.to_vec());
        assert_eq!(
            verify_with("general:gaps_in", "5", gaps([5.0; 4])).unwrap(),
            "Setting verified. The current value is 5 px."
        );
        assert_eq!(
            verify_with("general:gaps_in", "5", gaps([5.0, 5.0, 5.0, 10.0])).unwrap_err(),
            "Could not verify general:gaps_in. Expected 5 px, found 5 5 5 10 px."
        );
        assert!(verify_with("decoration:active_opacity", "0.9", |_| Some(vec![0.9])).is_ok());
        assert!(verify_with("general:gaps_in", "5", |_| None).is_err());
        for (key, value) in [
            ("general:gaps_in", "7"),
            ("general:gaps_in", "true"),
            ("animations:enabled", "1"),
        ] {
            assert_eq!(
                verify_with(key, value, |_| panic!("Unknown presets must not be read"))
                    .unwrap_err(),
                "Unknown desktop setting."
            );
        }
    }
}
