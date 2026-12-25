//! What gives the look: the variables at the start of `zingy.css`, the file to change them and
//! the themes of the site.

use std::{collections::BTreeMap, fs};

const CSS: &str = include_str!("../assets/zingy.css");
/// The one to copy. Each line has a variable, inside a comment.
const TO_COPY: &str = include_str!("../examples/theme.css");

type Theme = BTreeMap<String, String>;

/// What the first `:root` sets, in order, whether or not it is in a comment.
fn variables(css: &str) -> Vec<(String, String)> {
    let (_, rest) = css.split_once(":root {").expect("it has a `:root`");
    let (inside, _) = rest.split_once("\n}").expect("it ends");
    let line = |line: &str| {
        let line = line
            .trim()
            .trim_start_matches("/* ")
            .trim_end_matches(" */");
        let (name, value) = line.strip_suffix(';')?.split_once(": ")?;
        name.starts_with("--").then(|| (name.into(), value.into()))
    };
    inside.lines().filter_map(line).collect()
}

/// The ones of the site, on top of what Zingy has. The first one is Zingy alone.
fn themes() -> Vec<(String, Theme)> {
    let default: Theme = variables(CSS).into_iter().collect();
    let mut all = vec![("zingy".to_owned(), default.clone())];
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../site/assets/themes");
    for file in fs::read_dir(folder).unwrap() {
        let file = file.unwrap();
        let mut theme = default.clone();
        for (name, value) in variables(&fs::read_to_string(file.path()).unwrap()) {
            assert!(default.contains_key(&name), "{file:?} has {name}");
            theme.insert(name, value);
        }
        all.push((file.file_name().to_string_lossy().into_owned(), theme));
    }
    assert!(all.len() > 2);
    all
}

#[test]
fn the_file_to_copy_has_every_variable() {
    let expected = variables(CSS);
    assert!(expected.len() > 25);
    assert_eq!(
        variables(TO_COPY),
        expected,
        "zingy/examples/theme.css must have the variables of zingy.css, with the same values"
    );
    // As it comes, it changes nothing.
    let mut rest = TO_COPY.to_owned();
    while let Some((before, after)) = rest.split_once("/*") {
        rest = before.to_owned() + after.split_once("*/").unwrap().1;
    }
    let rest: String = rest.split_whitespace().collect();
    assert_eq!(rest, ":root{}");
}

#[test]
fn every_variable_is_used() {
    for (name, _) in variables(CSS) {
        let used = [")", ","].map(|end| CSS.contains(&format!("var({name}{end}")));
        assert!(used.contains(&true), "{name}");
    }
}

/// A color written in a rule wouldn't change with the others.
#[test]
fn no_rule_has_a_color_of_its_own() {
    let (_, rules) = CSS.split_once("\n}\n").unwrap();
    // On paper it is always black on white, and what is signed is as the image will be.
    let expected = [
        ".print-sheet { --text: #000",
        ".signature-pad canvas",
        "--background: #fff",
    ];
    for line in rules.lines() {
        // The mask isn't seen: it only says how much is hidden.
        let line = line.replace("linear-gradient(#000 ", "");
        // Browsers whose `::backdrop` has no variables need the value there too.
        let line = line.replace("var(--backdrop, rgb(0 0 0 / .5))", "");
        let own = line
            .split(['{', ';'])
            .filter_map(|part| part.split_once(": "));
        let mut own = own.map(|(_, value)| value);
        let fixed = own.any(|v| v.contains('#') || v.contains("rgb(") || v.contains("light-dark("));
        assert!(
            !fixed || expected.iter().any(|e| line.contains(e)),
            "{line}"
        );
    }
}

type Color = [f64; 3];

/// `#rgb`, `#rrggbb` or `light-dark()` with two of them, which is how the colors are written.
fn color(theme: &Theme, name: &str, dark: bool) -> Color {
    let value = theme[&format!("--{name}")].as_str();
    let value = match value.strip_prefix("light-dark(") {
        Some(both) => {
            let (light, other) = both.trim_end_matches(')').split_once(", ").unwrap();
            if dark { other } else { light }
        }
        None => value,
    };
    let digits = value
        .strip_prefix('#')
        .unwrap_or_else(|| panic!("--{name}: {value}"));
    let digits: String = match digits.len() {
        3 => digits.chars().flat_map(|digit| [digit, digit]).collect(),
        _ => digits.into(),
    };
    [0, 2, 4].map(|at| f64::from(u8::from_str_radix(&digits[at..at + 2], 16).unwrap()) / 255.0)
}

/// `color-mix(in srgb, first percent%, second)`.
fn mix(first: Color, percent: f64, second: Color) -> Color {
    [0, 1, 2].map(|i| (first[i] * percent + second[i] * (100.0 - percent)) / 100.0)
}

/// The one of WCAG, from 1 to 21.
fn contrast(one: Color, other: Color) -> f64 {
    let light = |color: Color| {
        let [r, g, b] = color.map(|c| match c <= 0.04045 {
            true => c / 12.92,
            false => ((c + 0.055) / 1.055).powf(2.4),
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (one, other) = (light(one), light(other));
    one.max(other) / one.min(other)
}

#[test]
fn measures_the_contrast() {
    let (black, white, gray) = ([0.0; 3], [1.0; 3], [119.0 / 255.0; 3]);
    assert!((contrast(black, white) - 21.0).abs() < 0.001);
    assert!((contrast(gray, white) - 4.478).abs() < 0.001);
}

/// WCAG AA: 4.5 for the texts, and 3 for the edge of the fields, the focus and the charts.
#[test]
fn everything_can_be_read() {
    let mut wrong = Vec::new();
    for (theme_name, theme) in themes() {
        for dark in [false, true] {
            let get = |name: &str| color(&theme, name, dark);
            let (background, surface) = (get("background"), get("surface"));
            let on = |tone: &str, percent: f64| mix(get(tone), percent, surface);
            let mut check = |what: &str, one: Color, other: Color, least: f64| {
                let found = contrast(one, other);
                if found < least {
                    let mode = if dark { "dark" } else { "light" };
                    wrong.push(format!("{theme_name}, {mode}: {what} {found:.2} < {least}"));
                }
            };
            for name in ["text", "muted", "primary", "success", "warning", "danger"] {
                check(&format!("{name} on the page"), get(name), background, 4.5);
                check(&format!("{name} on a card"), get(name), surface, 4.5);
            }
            check("the main button", get("on-primary"), get("primary"), 4.5);
            for tone in ["muted", "primary", "success", "warning", "danger"] {
                check(
                    &format!("text on {tone}, an alert"),
                    get("text"),
                    on(tone, 10.0),
                    4.5,
                );
                check(&format!("{tone} in a menu"), get(tone), on(tone, 10.0), 4.5);
                check(
                    &format!("text on {tone}, an event"),
                    get("text"),
                    on(tone, 14.0),
                    4.5,
                );
                check(
                    &format!("time on {tone}, an event"),
                    get("muted"),
                    on(tone, 14.0),
                    4.5,
                );
            }
            // What is chosen or marked, up to the darkest cell of a pivot table.
            check(
                "primary on what is chosen",
                get("primary"),
                on("primary", 14.0),
                4.5,
            );
            check(
                "muted on what is chosen",
                get("muted"),
                on("primary", 14.0),
                4.5,
            );
            check(
                "text on the darkest cell",
                get("text"),
                on("primary", 38.0),
                4.5,
            );
            check("text on a group", get("text"), on("border", 35.0), 4.5);
            let board = mix(get("border"), 35.0, background);
            check("muted on a board", get("muted"), board, 4.5);
            for (name, tone) in [("removed", "danger"), ("added", "success")] {
                let behind = mix(get(tone), 12.0, background);
                check(&format!("what was {name}"), get(tone), behind, 4.5);
            }
            for name in ["field-border", "primary", "star"] {
                check(&format!("{name} on the page"), get(name), background, 3.0);
                check(&format!("{name} on a card"), get(name), surface, 3.0);
            }
            for number in 1..=5 {
                let name = format!("series-{number}");
                check(&format!("{name} on a card"), get(&name), surface, 3.0);
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
