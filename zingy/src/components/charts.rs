//! Charts with the colors for series, and the tiny one that goes next to a figure.

use super::{Details, Table};
use crate::language::say;
use maud::{Html, ToHtml, html};
use std::{cmp::Reverse, f64::consts::TAU};

/// How many colors there are for series.
pub(super) const COLORS: usize = 5;

/// Parts of a whole, with the total in the middle. With more than 5, the smallest ones go
/// together at the end. To compare amounts that don't add up to anything, use
/// [`Bars`](super::Bars).
#[derive(Clone, Debug)]
pub struct Donut {
    label: String,
    parts: Vec<(String, u64)>,
    other: String,
}

impl Donut {
    /// `label` says what it shows, for screen readers.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            parts: Vec::new(),
            other: say("Other", "Otros").into(),
        }
    }
    pub fn part(mut self, name: impl Into<String>, value: u64) -> Self {
        self.parts.push((name.into(), value));
        self
    }
    /// The name of the smallest ones together.
    pub fn other_text(mut self, text: impl Into<String>) -> Self {
        self.other = text.into();
        self
    }

    /// The ones to draw, in the order they were added.
    fn shown(&self) -> Vec<(&str, u128)> {
        let sizes: Vec<_> = self.parts.iter().map(|(_, value)| *value).collect();
        let order = largest(&sizes, COLORS);
        let part = |i: &usize| (self.parts[*i].0.as_str(), u128::from(self.parts[*i].1));
        let mut shown: Vec<_> = order.iter().map(part).collect();
        if self.parts.len() > COLORS {
            let all = sum(self.parts.iter().map(|(_, value)| *value));
            let rest = all - shown.iter().map(|(_, value)| value).sum::<u128>();
            shown.push((&self.other, rest));
        }
        shown
    }

    pub(super) fn html(&self) -> Html {
        let parts = self.shown();
        let values: Vec<_> = parts.iter().map(|(_, value)| *value).collect();
        let total: u128 = values.iter().sum();
        let percentages = percentages(&values);
        // Where each one starts and ends, from 0 to 1.
        let mut before = 0;
        let ends: Vec<_> = values
            .iter()
            .map(|value| {
                let start = before;
                before += value;
                let share = |n: u128| n as f64 / total.max(1) as f64;
                (share(start), share(before))
            })
            .collect();
        let several = values.iter().filter(|value| **value > 0).count() > 1;
        // The longest numbers are smaller, to fit in the hole.
        let size = (95.0 / total.to_string().len() as f64).min(18.0);
        html! {
            div.donut {
                svg viewBox="0 0 100 100" role="img" aria-label={ (self.label) ": " (total) } {
                    @if total == 0 { circle.nothing cx="50" cy="50" r="42" {} }
                    @for (i, (name, value)) in parts.iter().enumerate().filter(|(_, part)| part.1 > 0) {
                        g class={ "series-" (i + 1) } {
                            title { (name) ": " (value) " (" (percentages[i]) "%)" }
                            @let (start, end) = ends[i];
                            // An arc that ends where it starts isn't drawn.
                            @if end - start > 0.999 {
                                circle cx="50" cy="50" r="42" {}
                            } @else {
                                path d={ "M" (at(start, 42.0)) "A42 42 0 " (u8::from(end - start > 0.5)) " 1 " (at(end, 42.0)) } {}
                            }
                        }
                    }
                    @if several {
                        @for ((start, _), _) in ends.iter().zip(&values).filter(|(_, value)| **value > 0) {
                            path.gap d={ "M" (at(*start, 34.0)) "L" (at(*start, 50.0)) } {}
                        }
                    }
                    text x="50" y="50" font-size=(format!("{size:.1}")) { (total) }
                }
                ul.chart-legend {
                    @for (i, (name, value)) in parts.iter().enumerate() {
                        li {
                            i class={ "series-" (i + 1) } {}
                            span { (name) }
                            span.value { (value) }
                            span.value.muted { (percentages[i]) "%" }
                        }
                    }
                }
            }
        }
    }
}

/// Where the largest ones are, in the order they were. If there are more than `max`, one
/// less than that, to leave room for the rest together.
pub(super) fn largest<T: Ord>(values: &[T], max: usize) -> Vec<usize> {
    let mut order: Vec<_> = (0..values.len()).collect();
    if order.len() > max {
        order.sort_by_key(|i| Reverse(&values[*i]));
        order.truncate(max - 1);
        order.sort_unstable();
    }
    order
}

/// The point of a circle after that part of the turn, from 0 at the top to 1.
fn at(turn: f64, radius: f64) -> String {
    let (sin, cos) = (turn * TAU).sin_cos();
    format!("{:.3} {:.3}", 50.0 + radius * sin, 50.0 - radius * cos)
}

/// In whole numbers that add up to 100: what rounding down leaves goes to the ones that
/// lost the most. All 0 if there is nothing.
fn percentages(values: &[u128]) -> Vec<u128> {
    let total = values.iter().sum::<u128>();
    if total == 0 {
        return vec![0; values.len()];
    }
    let mut all: Vec<_> = values.iter().map(|value| value * 100 / total).collect();
    let mut order: Vec<_> = (0..values.len()).collect();
    order.sort_by_key(|i| Reverse(values[*i] * 100 % total));
    let left = 100 - all.iter().sum::<u128>();
    for i in order.into_iter().take(left as usize) {
        all[i] += 1;
    }
    all
}

/// Bigger than each number, so that it always fits.
pub(super) fn sum(values: impl Iterator<Item = u64>) -> u128 {
    values.map(u128::from).sum()
}

/// Tiny line without axes, for a table cell or next to a figure. It goes from its lowest
/// to its highest number, so it shows the shape and not the size: for that,
/// [`LineChart`](super::LineChart).
#[derive(Clone, Debug)]
pub struct Sparkline {
    label: String,
    values: Vec<u64>,
    texts: [String; 4],
}

impl Sparkline {
    /// `label` says what it shows. On hover, and for screen readers, some numbers follow it.
    pub fn new(label: impl Into<String>, values: impl IntoIterator<Item = u64>) -> Self {
        Self {
            label: label.into(),
            values: values.into_iter().collect(),
            texts: [
                say("first", "primero"),
                say("last", "último"),
                say("lowest", "mínimo"),
                say("highest", "máximo"),
            ]
            .map(Into::into),
        }
    }
    /// What goes before each number in the label.
    pub fn texts(
        mut self,
        first: impl Into<String>,
        last: impl Into<String>,
        lowest: impl Into<String>,
        highest: impl Into<String>,
    ) -> Self {
        self.texts = [first.into(), last.into(), lowest.into(), highest.into()];
        self
    }

    pub(super) fn html(&self) -> Html {
        let values = &self.values;
        let lowest = values.iter().min().copied().unwrap_or(0);
        let highest = values.iter().max().copied().unwrap_or(0);
        let point = |i: usize| {
            let x = match values.len() {
                1 => 50.0,
                n => i as f64 * 100.0 / (n - 1) as f64,
            };
            let y = match highest - lowest {
                0 => 50.0,
                range => 100.0 - (values[i] - lowest) as f64 * 100.0 / range as f64,
            };
            format!("{x:.2},{y:.2}")
        };
        let line: Vec<_> = (0..values.len()).map(point).collect();
        let mut label = self.label.clone();
        if let (Some(first), Some(last)) = (values.first(), values.last()) {
            let numbers = [*first, *last, lowest, highest];
            let numbers = self.texts.iter().zip(numbers);
            let numbers: Vec<_> = numbers.map(|(text, n)| format!("{text} {n}")).collect();
            label = format!("{label}: {}", numbers.join(", "));
        }
        html! {
            svg.sparkline viewBox="0 0 100 100" preserveAspectRatio="none" role="img" {
                title { (label) }
                polyline points=(line.join(" ")) {}
                // As in `LineChart`, a dot.
                @if let Some(last) = line.last() { path d={ "M" (last) "h0" } {} }
            }
        }
    }
}

/// A bar per row, divided in series, to compare the totals and what they are made of. Each
/// number appears on hover, and in a table.
#[derive(Clone, Debug)]
pub struct StackedBars {
    pub(super) label: String,
    pub(super) series: Vec<String>,
    pub(super) rows: Vec<(String, Vec<u64>)>,
    pub(super) texts: [String; 3],
}

impl StackedBars {
    /// `label` says what it shows, for screen readers. There are colors for 5 series: any
    /// others are all gray.
    pub fn new<T: Into<String>>(
        label: impl Into<String>,
        series: impl IntoIterator<Item = T>,
    ) -> Self {
        Self {
            label: label.into(),
            series: series.into_iter().map(Into::into).collect(),
            rows: Vec::new(),
            texts: [
                say("See the numbers", "Ver los números"),
                say("Name", "Nombre"),
                say("Total", "Total"),
            ]
            .map(Into::into),
        }
    }
    /// Adds a bar, with a number for each series. The ones missing count as 0.
    pub fn row(mut self, name: impl Into<String>, values: impl IntoIterator<Item = u64>) -> Self {
        let values = values.into_iter().chain(std::iter::repeat(0));
        let values = values.take(self.series.len()).collect();
        self.rows.push((name.into(), values));
        self
    }
    /// What opens the table with the numbers, and the headers of its first and last columns.
    pub fn texts(
        mut self,
        open: impl Into<String>,
        name: impl Into<String>,
        total: impl Into<String>,
    ) -> Self {
        self.texts = [open.into(), name.into(), total.into()];
        self
    }

    pub(super) fn html(&self) -> Html {
        if self.rows.is_empty() {
            return html! {};
        }
        let totals = self.rows.iter().map(|(_, row)| sum(row.iter().copied()));
        let max = totals.max().unwrap_or(0).max(1) as f64;
        html! {
            (legend(&self.series))
            ul.bars.stacked aria-label=(self.label) {
                @for (name, row) in &self.rows {
                    li {
                        span { (name) }
                        svg aria-hidden="true" { (self.bar(name, row, max)) }
                        span.value { (sum(row.iter().copied())) }
                    }
                }
            }
            (self.numbers())
        }
    }

    /// The table with all of them.
    pub(super) fn numbers(&self) -> Html {
        let [open, name, total] = &self.texts;
        let headers = [name].into_iter().chain(&self.series).chain([total]);
        let mut table = Table::new(headers);
        for (name, row) in &self.rows {
            let numbers = row.iter().map(|value| html! { (value) });
            let total = html! { (sum(row.iter().copied())) };
            table = table.row([html! { (name) }].into_iter().chain(numbers).chain([total]));
        }
        Details::new(open, table.to_html()).to_html()
    }

    /// Each part goes from the start to where it ends, with the ones before it on top.
    fn bar(&self, name: &str, row: &[u64], max: f64) -> Html {
        let mut end = 0;
        let mut parts = Vec::new();
        for (i, value) in row.iter().enumerate().filter(|(_, value)| **value > 0) {
            end += u128::from(*value);
            parts.push((i, value, format!("{:.2}%", end as f64 * 100.0 / max)));
        }
        html! {
            @for (i, value, end) in parts.iter().rev() {
                rect class={ "series-" (i + 1) } width=(end) height="100%" {
                    title { (name) ", " (self.series[*i]) ": " (value) }
                }
            }
            @for (_, _, end) in parts.iter().rev().skip(1) {
                line x1=(end) x2=(end) y2="100%" {}
            }
        }
    }
}

/// The color of each series.
pub(super) fn legend<T: AsRef<str>>(series: &[T]) -> Html {
    html! {
        ul.chart-legend.stacked-legend {
            @for (i, name) in series.iter().enumerate() {
                li { i class={ "series-" (i + 1) } {} span { (name.as_ref()) } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages_add_up() {
        for (values, expected) in [
            (vec![], vec![]),
            (vec![0, 0], vec![0, 0]),
            (vec![7], vec![100]),
            (vec![1, 1, 1], vec![34, 33, 33]),
            (vec![2, 1, 0], vec![67, 33, 0]),
            (vec![1, 999], vec![0, 100]),
            (vec![u128::from(u64::MAX); 3], vec![34, 33, 33]),
        ] {
            assert_eq!(percentages(&values), expected, "{values:?}");
        }
    }

    #[test]
    fn puts_the_smallest_parts_together() {
        let five = [("A", 1), ("B", 9), ("C", 3), ("D", 8), ("E", 7)];
        let five = five
            .into_iter()
            .fold(Donut::new("Sales"), |all, (name, n)| all.part(name, n));
        let names = |donut: &Donut| donut.shown().iter().map(|p| p.0).collect::<String>();
        assert_eq!(names(&five), "ABCDE");
        let six = five.part("F", 6).other_text("+");
        assert_eq!(names(&six), "BDEF+");
        assert_eq!(six.shown()[4].1, 4);
        // They don't overflow.
        let huge = (0..6).fold(Donut::new(""), |all, _| all.part("A", u64::MAX));
        assert_eq!(huge.shown()[4].1, u128::from(u64::MAX) * 2);
        assert!(huge.html().into_string().contains("font-size=\"4.5\""));
    }

    #[test]
    fn draws_any_number_of_parts() {
        let draw = |donut: &Donut| donut.html().into_string();
        let none = Donut::new("Sales");
        assert!(draw(&none).contains("class=\"nothing\""));
        let zero = none.part("<A>", 0);
        let html = draw(&zero);
        assert!(html.contains("class=\"nothing\"") && html.contains(">0%<"));
        // The whole circle, without gaps.
        let html = draw(&zero.clone().part("B", 5));
        assert!(html.contains("<circle") && !html.contains("<path") && !html.contains("nothing"));
        assert!(html.contains("&lt;A&gt;") && html.contains("aria-label=\"Sales: 5\""));
        let html = draw(&zero.part("B", 1).part("C", 3));
        assert!(html.contains("M50.000 8.000A42 42 0 0 1 92.000 50.000"));
        assert!(html.contains("M92.000 50.000A42 42 0 1 1 50.000 8.000"));
        assert_eq!(html.matches("class=\"gap\"").count(), 2);
        assert!(html.contains("<title>C: 3 (75%)</title>"));
        let html = draw(&Donut::new("").part("A", u64::MAX).part("B", 1));
        assert!(html.contains("<circle") && !html.contains("NaN"));
    }

    #[test]
    fn says_the_numbers_of_a_line() {
        let draw = |values: &[u64]| {
            let line = Sparkline::new("<Sales>", values.iter().copied());
            line.html().into_string()
        };
        let html = draw(&[2, 1, 5, 3]);
        assert!(html.contains("&lt;Sales&gt;: first 2, last 3, lowest 1, highest 5</title>"));
        assert!(html.contains("points=\"0.00,75.00 33.33,100.00 66.67,0.00 100.00,50.00\""));
        assert!(html.contains("d=\"M100.00,50.00h0\""));
        let empty = draw(&[]);
        assert!(empty.contains("&lt;Sales&gt;</title>") && !empty.contains("<path"));
        assert!(draw(&[7]).contains("points=\"50.00,50.00\""));
        assert!(draw(&[0, 0]).contains("points=\"0.00,50.00 100.00,50.00\""));
        assert!(draw(&[0, u64::MAX]).contains("points=\"0.00,100.00 100.00,0.00\""));
    }

    #[test]
    fn divides_bars_on_one_scale() {
        let chart = StackedBars::new("Load", ["<Open>", "Late", "Done"]);
        assert_eq!(chart.html().into_string(), "");
        let html = chart
            .row("Ana", [2, 0, 6, 9])
            .row("<b>", [1])
            .row("Nobody", [])
            .html()
            .into_string();
        // The number without a series doesn't count, and what is 0 isn't drawn.
        for width in ["100.00%", "25.00%", "12.50%"] {
            let found = html.matches(&format!("width=\"{width}\"")).count();
            assert_eq!(found, 1, "{width}");
        }
        assert_eq!(html.matches("<rect").count(), 3);
        assert_eq!(html.matches("<line").count(), 1);
        assert!(html.contains("<title>Ana, Done: 6</title>"));
        assert!(html.contains("<title>&lt;b&gt;, &lt;Open&gt;: 1</title>"));
        assert!(html.contains("<td>8</td>"));
        let huge = StackedBars::new("", ["A", "B"]).row("", [u64::MAX; 2]);
        assert!(
            huge.html()
                .into_string()
                .contains(&(u128::from(u64::MAX) * 2).to_string())
        );
    }
}
