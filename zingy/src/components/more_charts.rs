//! Charts for amounts over time and their parts, what is left after each step, and two
//! numbers against each other.

use super::charts::{COLORS, StackedBars, largest, legend, sum};
use super::line_chart::round_half;
use super::{Details, Table};
use crate::language::{decimal, say};
use maud::{Html, ToHtml, html};
use std::{borrow::Cow, collections::HashMap};

/// How many letters of the names below a chart fit side by side on a phone, and from the
/// width where the CSS shows more of them.
const NARROW: usize = 32;
const WIDE: usize = 80;

/// A column per period, divided in series, for how a total changes over time and what it is
/// made of. Each number appears on hover, and in a table. To compare things with a name,
/// [`StackedBars`] leaves more room for it.
#[derive(Clone, Debug)]
pub struct StackedColumns {
    data: StackedBars,
    other: String,
}

impl StackedColumns {
    /// `label` says what it shows, for screen readers. With more than 5 series, the drawing
    /// puts the smallest ones together, and the table still has them all.
    pub fn new<T: Into<String>>(
        label: impl Into<String>,
        series: impl IntoIterator<Item = T>,
    ) -> Self {
        Self {
            data: StackedBars::new(label, series),
            other: say("Other", "Otros").into(),
        }
    }
    /// Adds one on the right, with a number for each series. The ones missing count as 0.
    pub fn column(
        mut self,
        name: impl Into<String>,
        values: impl IntoIterator<Item = u64>,
    ) -> Self {
        self.data = self.data.row(name, values);
        self
    }
    /// The name of the smallest series together.
    pub fn other_text(mut self, text: impl Into<String>) -> Self {
        self.other = text.into();
        self
    }
    /// What opens the table with the numbers, and the headers of its first and last columns.
    pub fn texts(
        mut self,
        open: impl Into<String>,
        name: impl Into<String>,
        total: impl Into<String>,
    ) -> Self {
        self.data = self.data.texts(open, name, total);
        self
    }

    pub(super) fn html(&self) -> Html {
        let StackedBars {
            label,
            series,
            rows,
            ..
        } = &self.data;
        if rows.is_empty() {
            return html! {};
        }
        let sizes: Vec<_> = (0..series.len())
            .map(|i| sum(rows.iter().map(|(_, row)| row[i])))
            .collect();
        let shown = largest(&sizes, COLORS);
        let mut names: Vec<&str> = shown.iter().map(|i| series[*i].as_str()).collect();
        if series.len() > COLORS {
            names.push(&self.other);
        }
        let totals: Vec<_> = rows
            .iter()
            .map(|(_, row)| sum(row.iter().copied()))
            .collect();
        let half = round_half(totals.iter().max().copied().unwrap_or(0));
        let periods: Vec<_> = rows.iter().map(|(name, _)| name.as_str()).collect();
        let wide = every(&periods, WIDE);
        // Those of the narrow one are also in the wide one.
        let narrow = every(&periods, NARROW).next_multiple_of(wide);
        let fits =
            |i: usize, every: usize| i.is_multiple_of(every) && (i == 0 || i + every <= rows.len());
        html! {
            (legend(&names))
            div.stacked-columns {
                div.line-chart {
                    div.scale aria-hidden="true" { span { (half.saturating_mul(2)) } span { (half) } span { "0" } }
                    svg.lines viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true" {
                        path.grid d="M0 0H100M0 50H100M0 100H100" {}
                    }
                    ol.skips[narrow > 1].skips-if-narrow[narrow > 1 && wide == 1] aria-label=(label) {
                        @for (i, ((name, row), total)) in rows.iter().zip(&totals).enumerate() {
                            li title={ (name) ": " (total) } {
                                svg aria-hidden="true" {
                                    (self.parts(name, *total, &split(row, &shown, *total), &names, half as f64 * 2.0))
                                }
                                span.name.unseen[!fits(i, wide)].if-wide[fits(i, wide) && !fits(i, narrow)] { (name) }
                                span.unseen { ": " (total) }
                            }
                        }
                    }
                }
            }
            (self.data.numbers())
        }
    }

    /// Each part goes from the bottom to where it ends, with the ones before it on top.
    fn parts(&self, period: &str, total: u128, row: &[u128], names: &[&str], top: f64) -> Html {
        let mut end = 0;
        let mut parts = Vec::new();
        for (i, value) in row.iter().enumerate().filter(|(_, value)| **value > 0) {
            end += value;
            parts.push((
                i,
                value,
                format!("{:.2}%", 100.0 - end as f64 * 100.0 / top),
            ));
        }
        html! {
            @for (i, value, y) in parts.iter().rev() {
                rect class={ "series-" (i + 1) } y=(y) width="100%" height="100%" {
                    title { (period) ", " (names[*i]) ": " (value) " (" (self.data.texts[2]) ": " (total) ")" }
                }
            }
            @for (_, _, y) in parts.iter().rev().skip(1) {
                line x2="100%" y1=(y) y2=(y) {}
            }
        }
    }
}

/// The numbers of the series shown and, if there are others, what they add up to.
fn split(row: &[u64], shown: &[usize], total: u128) -> Vec<u128> {
    let mut parts: Vec<_> = shown.iter().map(|i| u128::from(row[*i])).collect();
    if shown.len() < row.len() {
        parts.push(total - parts.iter().sum::<u128>());
    }
    parts
}

/// One in how many names to show, so that they fit where there is room for that many
/// letters. While all of them are shown, they can take several lines.
fn every(names: &[&str], room: usize) -> usize {
    let words = names.iter().flat_map(|name| name.split_whitespace());
    let word = words.map(|word| word.chars().count()).max().unwrap_or(0);
    if (word + 1) * names.len() <= room {
        return 1;
    }
    let name = names.iter().map(|name| name.chars().count()).max();
    ((name.unwrap_or(0) + 2) * names.len()).div_ceil(room)
}

/// How many are left after each step of a process, such as from visiting a shop to buying.
/// Each step says its number and the percentage that went on from the one before.
#[derive(Clone, Debug)]
pub struct Funnel {
    label: String,
    steps: Vec<(String, u64)>,
    texts: [String; 5],
}

impl Funnel {
    /// `label` says what it shows, for screen readers.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            steps: Vec::new(),
            texts: [
                say("See the numbers", "Ver los números"),
                say("Step", "Paso"),
                say("How many", "Cantidad"),
                say("From the previous one", "Respecto al anterior"),
                say("From the first one", "Respecto al primero"),
            ]
            .map(Into::into),
        }
    }
    /// Adds one at the end. The width of each bar is compared with the first one, or with
    /// the largest if any step is larger than the first.
    pub fn step(mut self, name: impl Into<String>, value: u64) -> Self {
        self.steps.push((name.into(), value));
        self
    }
    /// What opens the table with the numbers, and the headers of its columns.
    pub fn texts(
        mut self,
        open: impl Into<String>,
        name: impl Into<String>,
        value: impl Into<String>,
        from_previous: impl Into<String>,
        from_first: impl Into<String>,
    ) -> Self {
        self.texts = [
            open.into(),
            name.into(),
            value.into(),
            from_previous.into(),
            from_first.into(),
        ];
        self
    }

    pub(super) fn html(&self) -> Html {
        let Some((_, first)) = self.steps.first() else {
            return html! {};
        };
        let max = self.steps.iter().map(|(_, value)| *value).max();
        let max = max.unwrap_or(0).max(1) as f64;
        let [open, name, value, from_previous, from_first] = &self.texts;
        let mut table = Table::new([name, value, from_previous, from_first]).numeric(1..=3);
        let mut steps = Vec::new();
        for (i, (name, value)) in self.steps.iter().enumerate() {
            let part = i
                .checked_sub(1)
                .map(|before| percentage(*value, self.steps[before].1));
            table = table.row([
                html! { (name) },
                html! { (value) },
                html! { @if let Some(part) = &part { (part) } },
                html! { @if i > 0 { (percentage(*value, *first)) } },
            ]);
            steps.push((name, value, part));
        }
        html! {
            ol.funnel aria-label=(self.label) {
                @for (name, value, part) in &steps {
                    @let width = **value as f64 * 100.0 / max;
                    li title={ (name) ": " (value) @if let Some(part) = part { " (" (from_previous) ": " (part) ")" } } {
                        span.name { (name) }
                        svg aria-hidden="true" {
                            rect x=(format!("{:.2}%", 50.0 - width / 2.0)) width=(format!("{width:.2}%")) height="100%" {}
                        }
                        span.value { (value) }
                        span.value.muted {
                            @if let Some(part) = part {
                                span.unseen { (from_previous) ": " }
                                (part)
                            }
                        }
                    }
                }
            }
            (Details::new(open, table.to_html()))
        }
    }
}

/// Rounded, but it says 0% only for nothing, and 100% only if none is missing. A dash if
/// there is nothing to compare with.
pub(super) fn percentage(value: impl Into<u128>, whole: impl Into<u128>) -> Cow<'static, str> {
    let (value, whole) = (value.into(), whole.into());
    if whole == 0 {
        return "–".into();
    }
    match (value * 100 + whole / 2) / whole {
        0 if value > 0 => "<1%".into(),
        100 if value < whole => "99%".into(),
        rounded => format!("{rounded}%").into(),
    }
}

/// How many groups there are shapes for.
const SHAPES: usize = 3;

/// Around 0, all of about the same size.
const PATHS: [&str; SHAPES] = [
    "M-5 0a5 5 0 1 0 10 0a5 5 0 1 0-10 0",
    "M0-6L6 5H-6Z",
    "M-4.5-4.5H4.5V4.5H-4.5Z",
];

/// From more points than this, those that would touch are drawn as one.
const FEW: usize = 500;

/// Points for whether two numbers have to do with each other, such as the size and the
/// price of houses. Those in the same place are drawn as one, larger from 10, which says
/// how many they are on hover.
///
/// Up to 500 points, there is also a table with them. With more, put a [`Table`] with
/// [`Pagination`](super::Pagination) next to it if each one matters.
#[derive(Clone, Debug)]
pub struct ScatterChart {
    label: String,
    axes: [String; 2],
    groups: Vec<(String, Vec<Point>)>,
    other: String,
    texts: [String; 4],
}

#[derive(Clone, Debug)]
struct Point {
    x: f64,
    y: f64,
    name: Option<String>,
}

impl ScatterChart {
    /// `label` says what it shows, for screen readers. `x` and `y` are the names of the
    /// axes, with their unit if they have one.
    pub fn new(label: impl Into<String>, x: impl Into<String>, y: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            axes: [x.into(), y.into()],
            groups: Vec::new(),
            other: say("Other", "Otros").into(),
            texts: [
                say("See the numbers", "Ver los números"),
                say("Name", "Nombre"),
                say("Group", "Grupo"),
                say("Points", "Puntos"),
            ]
            .map(Into::into),
        }
    }
    /// The points added after this are of this group. Each group has its color and its
    /// shape. There are 3: with more groups, the smallest ones go together.
    pub fn group(mut self, name: impl Into<String>) -> Self {
        self.groups.push((name.into(), Vec::new()));
        self
    }
    /// Without effect if a number is infinite or not a number.
    pub fn point(self, x: impl Into<f64>, y: impl Into<f64>) -> Self {
        self.add(x.into(), y.into(), None)
    }
    /// A [`Self::point`] with a name, which appears on hover.
    pub fn named_point(
        self,
        name: impl Into<String>,
        x: impl Into<f64>,
        y: impl Into<f64>,
    ) -> Self {
        self.add(x.into(), y.into(), Some(name.into()))
    }
    /// The name of the smallest groups together.
    pub fn other_text(mut self, text: impl Into<String>) -> Self {
        self.other = text.into();
        self
    }
    /// What opens the table with the numbers, the headers of its first columns, and what
    /// goes before how many points there are.
    pub fn texts(
        mut self,
        open: impl Into<String>,
        name: impl Into<String>,
        group: impl Into<String>,
        points: impl Into<String>,
    ) -> Self {
        self.texts = [open.into(), name.into(), group.into(), points.into()];
        self
    }

    fn add(mut self, x: f64, y: f64, name: Option<String>) -> Self {
        if x.is_finite() && y.is_finite() {
            if self.groups.is_empty() {
                self = self.group("");
            }
            if let Some((_, points)) = self.groups.last_mut() {
                points.push(Point { x, y, name });
            }
        }
        self
    }

    /// The groups to draw, in the order they were added.
    fn shown(&self) -> Vec<(&str, Vec<&Point>)> {
        let sizes: Vec<_> = self.groups.iter().map(|(_, points)| points.len()).collect();
        let order = largest(&sizes, SHAPES);
        let group = |i: &usize| {
            let (name, points) = &self.groups[*i];
            (name.as_str(), points.iter().collect())
        };
        let mut shown: Vec<_> = order.iter().map(group).collect();
        if self.groups.len() > SHAPES {
            let rest = self.groups.iter().enumerate();
            let rest = rest.filter(|(i, _)| !order.contains(i));
            let rest = rest.flat_map(|(_, (_, points))| points).collect();
            shown.push((&self.other, rest));
        }
        shown
    }

    pub(super) fn html(&self) -> Html {
        let points = || self.groups.iter().flat_map(|(_, points)| points);
        let count = points().count();
        if count == 0 {
            return html! {};
        }
        let x = Axis::new(points().map(|point| point.x));
        let y = Axis::new(points().map(|point| point.y));
        let groups = self.shown();
        // In percentages of the drawing. The large ones are about the size of a point.
        let cell = if count > FEW { (1.25, 4.0) } else { (0.1, 0.4) };
        let [x_name, y_name] = &self.axes;
        let marks = x.marks();
        // On a phone, one in how many numbers fits.
        let letters: usize = marks.iter().map(|(_, text, _)| text.len() + 1).sum();
        let every = letters.div_ceil(NARROW);
        html! {
            div.scatter {
                @if groups.iter().any(|(name, _)| !name.is_empty()) {
                    ul.chart-legend.stacked-legend {
                        @for (i, (name, _)) in groups.iter().enumerate().filter(|(_, group)| !group.0.is_empty()) {
                            li {
                                svg viewBox="-7 -7 14 14" aria-hidden="true" { path class={ "series-" (i + 1) } d=(PATHS[i]) {} }
                                span { (name) }
                            }
                        }
                    }
                }
                p.axis-name { (y_name) }
                div.line-chart {
                    div.scale aria-hidden="true" { @for (_, text, _) in y.marks().iter().rev() { span { (text) } } }
                    svg role="img" aria-label={ (self.label) ". " (self.texts[3]) ": " (count) } {
                        @for (at, _, zero) in &marks { line.zero[*zero] x1=(percent(*at)) x2=(percent(*at)) y2="100%" {} }
                        @for (at, _, zero) in y.marks() { line.zero[zero] y1=(percent(100.0 - at)) y2=(percent(100.0 - at)) x2="100%" {} }
                        @for (i, (name, points)) in groups.iter().enumerate() {
                            g class={ "series-" (i + 1) } {
                                @for points in together(points, &x, &y, cell) {
                                    // A drawing inside, since a path can't be placed with percentages.
                                    svg x=(percent(mean(&points, |point| x.at(point.x))))
                                        y=(percent(100.0 - mean(&points, |point| y.at(point.y))))
                                    {
                                        path class=[(points.len() >= 10).then_some("many")] d=(PATHS[i]) { title { (self.title(name, &points)) } }
                                    }
                                }
                            }
                        }
                    }
                    div.marks aria-hidden="true" {
                        @for (i, (_, text, _)) in marks.iter().enumerate() {
                            span { span.if-wide[!i.is_multiple_of(every)] { (text) } }
                        }
                    }
                }
                p.axis-name { (x_name) }
            }
            @if count <= FEW { (self.numbers()) }
        }
    }

    /// What a mark says on hover, for the points in it.
    fn title(&self, group: &str, points: &[&Point]) -> String {
        let mut names: Vec<_> = points.iter().filter_map(|p| p.name.as_deref()).collect();
        if names.len() > 5 {
            names.truncate(5);
            names.push("…");
        }
        let mut lines = vec![names.join(", "), group.into()];
        if points.len() > 1 {
            lines.push(format!("{}: {}", self.texts[3], points.len()));
        }
        let [x, y] = &self.axes;
        lines.push(format!("{x}: {}", range(points.iter().map(|p| p.x))));
        lines.push(format!("{y}: {}", range(points.iter().map(|p| p.y))));
        lines.retain(|line| !line.is_empty());
        lines.join("\n")
    }

    /// The table, with only the columns that say something.
    fn numbers(&self) -> Html {
        let points = || {
            let groups = self.groups.iter();
            groups.flat_map(|(group, points)| points.iter().map(move |point| (group, point)))
        };
        let named = points().any(|(_, point)| point.name.is_some());
        let grouped = points().any(|(group, _)| !group.is_empty());
        let [open, name, group, _] = &self.texts;
        let headers = [named.then_some(name), grouped.then_some(group)];
        let headers: Vec<_> = headers.into_iter().flatten().chain(&self.axes).collect();
        let columns = headers.len();
        let mut table = Table::new(headers).numeric(columns - 2..columns);
        for (group, point) in points() {
            let name = named.then(|| html! { (point.name.as_deref().unwrap_or_default()) });
            let group = grouped.then(|| html! { (group) });
            let numbers = [point.x, point.y].map(|n| html! { (number(n)) });
            table = table.row([name, group].into_iter().flatten().chain(numbers));
        }
        Details::new(open, table.to_html()).to_html()
    }
}

/// The points that go in the same cell of the drawing, which has that width and height.
fn together<'a>(
    points: &[&'a Point],
    x: &Axis,
    y: &Axis,
    (width, height): (f64, f64),
) -> Vec<Vec<&'a Point>> {
    let mut found = HashMap::new();
    let mut cells: Vec<Vec<_>> = Vec::new();
    for point in points {
        let cell = (
            (x.at(point.x) / width).round() as i64,
            (y.at(point.y) / height).round() as i64,
        );
        let i = *found.entry(cell).or_insert(cells.len());
        if i == cells.len() {
            cells.push(Vec::new());
        }
        cells[i].push(*point);
    }
    cells
}

fn mean(points: &[&Point], at: impl Fn(&Point) -> f64) -> f64 {
    points.iter().map(|point| at(point)).sum::<f64>() / points.len() as f64
}

fn percent(value: f64) -> String {
    format!("{value:.2}%")
}

/// The lowest and the highest, or only one if they read the same.
fn range(values: impl Iterator<Item = f64> + Clone) -> String {
    let lowest = number(values.clone().fold(f64::INFINITY, f64::min));
    let highest = number(values.fold(f64::NEG_INFINITY, f64::max));
    if lowest == highest {
        return lowest;
    }
    format!("{lowest} – {highest}")
}

/// Up to 10 digits, which hides what adding decimals leaves, such as 0.30000000000000004.
/// The ones with many zeros are written like 1.5e20.
pub(super) fn number(value: f64) -> String {
    let rounded = format!("{value:.9e}").parse().unwrap_or(value);
    // The largest number there is would round to infinite.
    let value: f64 = if f64::is_finite(rounded) {
        rounded
    } else {
        value
    };
    if value == 0.0 {
        "0".into()
    } else if (1e-4..1e10).contains(&value.abs()) {
        decimal(value.to_string())
    } else {
        decimal(format!("{value:e}"))
    }
}

/// From a round number to another, in steps of 1, 2 or 5 and its zeros.
struct Axis {
    step: f64,
    /// Where it starts, in steps from 0.
    first: f64,
    steps: u32,
}

impl Axis {
    /// The numbers must be finite.
    fn new(values: impl Iterator<Item = f64> + Clone) -> Self {
        let mut lowest = values.clone().fold(f64::INFINITY, f64::min);
        let mut highest = values.fold(f64::NEG_INFINITY, f64::max);
        let size = lowest.abs().max(highest.abs());
        // Divided before subtracting, so that it isn't infinite.
        let mut part = highest / 6.0 - lowest / 6.0;
        // Without enough difference, it goes in the middle.
        if part < size * 1e-9 || part < 1e-290 {
            let margin = if size < 1e-280 { 1.0 } else { size / 2.0 };
            lowest = (lowest - margin).max(f64::MIN);
            highest = (highest + margin).min(f64::MAX);
            part = highest / 6.0 - lowest / 6.0;
        }
        let zeros = part.log10().floor();
        // Read from a text, since powers of 10 below 1 aren't exact.
        let zeros: f64 = format!("1e{zeros}").parse().unwrap_or(1.0);
        let step = [1.0, 2.0, 5.0].map(|n| n * zeros);
        let step = step.into_iter().find(|step| *step >= part * 0.999_999);
        let step = step.unwrap_or(10.0 * zeros);
        // 0.3 / 0.1 isn't exactly 3.
        let steps = |value: f64, round: fn(f64) -> f64| {
            let steps = value / step;
            if (steps - steps.round()).abs() < 1e-6 {
                steps.round()
            } else {
                round(steps)
            }
        };
        let first = steps(lowest, f64::floor);
        let steps = (steps(highest, f64::ceil) - first).max(1.0) as u32;
        Self { step, first, steps }
    }

    /// Where a number goes, from 0 to 100.
    fn at(&self, value: f64) -> f64 {
        (value / self.step - self.first) * 100.0 / f64::from(self.steps)
    }

    /// The round numbers: where they go, how they read, and whether it is 0.
    fn marks(&self) -> Vec<(f64, String, bool)> {
        (0..=self.steps)
            .map(|i| {
                let steps = self.first + f64::from(i);
                let value = (steps * self.step).clamp(f64::MIN, f64::MAX);
                let at = f64::from(i) * 100.0 / f64::from(self.steps);
                (at, number(value), steps == 0.0)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stacks_columns_on_a_round_scale() {
        let chart = StackedColumns::new("Orders", ["<Done>", "Late", "Lost"]);
        assert_eq!(chart.html().into_string(), "");
        let html = chart
            .column("Nov", [6, 0, 9])
            .column("<Dec>", [1])
            .column("Jan", [])
            .html()
            .into_string();
        // The scale goes up to 20.
        assert!(html.contains("<span>20</span><span>10</span><span>0</span>"));
        for y in ["25.00%", "70.00%", "95.00%"] {
            assert_eq!(html.matches(&format!(" y=\"{y}\"")).count(), 1, "{y}");
        }
        assert_eq!(html.matches("<rect").count(), 3);
        assert_eq!(html.matches("<line").count(), 1);
        assert!(html.contains("<title>Nov, Lost: 9 (Total: 15)</title>"));
        assert!(html.contains("<title>&lt;Dec&gt;, &lt;Done&gt;: 1 (Total: 1)</title>"));
        assert!(html.contains("title=\"Jan: 0\"") && html.contains("<td>15</td>"));
        // Without series, and with nothing to compare.
        let none = StackedColumns::new("", [""; 0]).column("A", [4]);
        assert!(none.html().into_string().contains("title=\"A: 0\""));
        let huge = StackedColumns::new("", ["A", "B"]).column("", [u64::MAX; 2]);
        let html = huge.html().into_string();
        assert!(html.contains(&(u128::from(u64::MAX) * 2).to_string()) && !html.contains("NaN"));
    }

    #[test]
    fn puts_the_smallest_series_together() {
        let chart = StackedColumns::new("", ["A", "B", "C", "D", "E", "F"]).other_text("Rest");
        let html = chart.column("May", [1, 9, 8, 7, 2, 6]).html().into_string();
        assert_eq!(html.matches("<rect").count(), 5);
        assert!(html.contains("<title>May, Rest: 3 (Total: 33)</title>"));
        assert!(html.contains("<rect class=\"series-1\"") && html.contains("May, B: 9"));
        // The table has them all.
        assert!(!html.contains("series-6") && !html.contains("May, A") && html.contains(">E</th>"));
    }

    #[test]
    fn skips_names_that_do_not_fit() {
        for (names, room, expected) in [
            (vec![], 30, 1),
            (vec!["Nov", "Dec"], 30, 1),
            (vec!["Nov 2026", "Dec 2026"], 10, 1),
            (vec!["Dec 1"; 30], 70, 3),
            (vec!["Dec 1"; 30], 30, 7),
        ] {
            assert_eq!(every(&names, room), expected, "{names:?}");
        }
        let days = (1..=31).fold(StackedColumns::new("", ["A"]), |chart, day| {
            chart.column(format!("Dec {day}"), [day])
        });
        let html = days.html().into_string();
        // All of them are there for screen readers.
        assert_eq!(html.matches("class=\"name").count(), 31);
        assert!(html.contains("<span class=\"name\">Dec 1</span>"));
        assert!(html.contains("<span class=\"name unseen\">Dec 2</span>"));
        assert!(html.contains("<span class=\"name if-wide\">"));
        assert!(html.contains("<span class=\"name unseen\">Dec 31</span>"));
    }

    #[test]
    fn says_what_goes_on_from_each_step() {
        for (value, whole, expected) in [
            (0, 5, "0%"),
            (1, 1000, "<1%"),
            (2, 3, "67%"),
            (999, 1000, "99%"),
            (5, 5, "100%"),
            (3, 2, "150%"),
            (0, 0, "–"),
            (4, 0, "–"),
            (u64::MAX, u64::MAX, "100%"),
        ] {
            assert_eq!(percentage(value, whole), expected, "{value}/{whole}");
        }
    }

    #[test]
    fn centers_the_steps() {
        let funnel = Funnel::new("Sales");
        assert_eq!(funnel.html().into_string(), "");
        let funnel = funnel.step("<Visits>", 200);
        let html = funnel.html().into_string();
        assert!(
            html.contains("x=\"0.00%\" width=\"100.00%\"")
                && !html.contains("From the previous one: ")
        );
        let html = funnel.step("Cart", 50).step("Order", 0).html();
        let html = html.into_string();
        assert!(html.contains("x=\"37.50%\" width=\"25.00%\""));
        assert!(html.contains("x=\"50.00%\" width=\"0.00%\""));
        assert!(html.contains("title=\"&lt;Visits&gt;: 200\""));
        assert!(html.contains("title=\"Cart: 50 (From the previous one: 25%)\""));
        // One larger than the first still fits.
        let html = Funnel::new("").step("A", 5).step("B", 10).html();
        let html = html.into_string();
        assert!(html.contains("x=\"25.00%\" width=\"50.00%\"") && html.contains("200%"));
        let html = Funnel::new("").step("A", 0).step("B", 0).html();
        let html = html.into_string();
        assert!(html.contains("–") && !html.contains("NaN"));
    }

    #[test]
    fn rounds_the_axes() {
        let marks = |values: &[f64]| {
            let marks = Axis::new(values.iter().copied()).marks();
            let marks: Vec<_> = marks.into_iter().map(|(_, text, _)| text).collect();
            marks.join(" ")
        };
        for (values, expected) in [
            (vec![0.0, 20.0], "0 5 10 15 20"),
            (vec![3.0, 17.0], "0 5 10 15 20"),
            (vec![-7.0, 12.0], "-10 -5 0 5 10 15"),
            (vec![0.1, 0.3], "0.1 0.15 0.2 0.25 0.3"),
            (vec![0.0], "-1 -0.5 0 0.5 1"),
            (vec![-0.0, 0.0], "-1 -0.5 0 0.5 1"),
            (vec![8.0, 8.0], "4 6 8 10 12"),
            (vec![0.0, 4e20], "0 1e20 2e20 3e20 4e20"),
        ] {
            assert_eq!(marks(&values), expected, "{values:?}");
        }
        for values in [
            vec![f64::MIN, f64::MAX],
            vec![f64::MAX],
            vec![f64::MIN_POSITIVE, 0.0],
            vec![1e15, 1e15 + 1.0],
            vec![-1e-300, 1e300],
        ] {
            let axis = Axis::new(values.iter().copied());
            assert!((1..=8).contains(&axis.steps), "{values:?} {}", axis.steps);
            for value in &values {
                assert!((-0.1..=100.1).contains(&axis.at(*value)), "{values:?}");
            }
            let marks = marks(&values);
            assert!(!marks.contains("inf") && !marks.contains("NaN"), "{marks}");
        }
    }

    #[test]
    fn writes_numbers_that_can_be_read() {
        for (value, expected) in [
            (-0.0, "0"),
            (0.1 + 0.2, "0.3"),
            (-1234567.0, "-1234567"),
            (2.5e300, "2.5e300"),
            (0.00001, "1e-5"),
        ] {
            assert_eq!(number(value), expected);
        }
        assert!(!number(f64::MAX).contains("inf"));
    }

    #[test]
    fn places_the_points() {
        let empty = ScatterChart::new("Trips", "<Km>", "Minutes");
        let ignored = empty.clone().point(f64::NAN, 1).point(1, f64::INFINITY);
        assert_eq!(ignored.group("A").html().into_string(), "");
        // Without groups or names, no legend and only two columns.
        let html = empty.clone().point(0, 0).point(20, 5).html().into_string();
        assert!(html.contains("<svg x=\"0.00%\" y=\"100.00%\">"));
        assert!(html.contains("<svg x=\"100.00%\" y=\"0.00%\">"));
        assert!(!html.contains("chart-legend") && !html.contains(">Name<"));
        assert!(html.contains("aria-label=\"Trips. Points: 2\""));
        let html = empty
            .group("<Car>")
            .named_point("<b>", -2, 3.5)
            .named_point("Ana", -2, 3.5)
            .group("Bike")
            .point(4, 1)
            .html()
            .into_string();
        let title = "&lt;b&gt;, Ana\n&lt;Car&gt;\nPoints: 2\n&lt;Km&gt;: -2\nMinutes: 3.5</title>";
        assert!(html.contains(title), "{html}");
        assert!(html.contains("<title>Bike\n&lt;Km&gt;: 4\nMinutes: 1</title>"));
        assert!(html.contains(PATHS[1]) && !html.contains(PATHS[2]));
    }

    #[test]
    fn puts_the_smallest_groups_together() {
        let chart = ["A", "B", "C", "D"]
            .into_iter()
            .zip([1, 5, 2, 3])
            .fold(ScatterChart::new("", "X", "Y"), |chart, (name, count)| {
                (0..count).fold(chart.group(name), |chart, i| chart.point(i, i))
            });
        let shown = chart.shown();
        let shown: Vec<_> = shown
            .iter()
            .map(|(name, points)| (*name, points.len()))
            .collect();
        assert_eq!(shown, [("B", 5), ("D", 3), ("Other", 3)]);
    }

    #[test]
    fn stays_light_with_thousands() {
        let chart = (0..20_000u32).fold(ScatterChart::new("", "X", "Y"), |chart, i| {
            chart.point(i * 7919 % 10_007, i * 6011 % 9973)
        });
        let html = chart.html().into_string();
        let marks = html.matches("<path").count();
        assert!((1000..2300).contains(&marks), "{marks}");
        assert!(html.contains("Points: 20000") && !html.contains("<table"));
        assert!(html.len() < 600_000, "{}", html.len());
    }
}
