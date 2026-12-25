use super::{Details, Table};
use crate::language::say;
use maud::{Html, ToHtml, html};

/// Line for how an amount changes over many moments, such as the days of a month. For a
/// few, [`Columns`](super::Columns) says each number.
#[derive(Clone, Debug)]
pub struct LineChart {
    label: String,
    points: Vec<(String, u64)>,
    texts: [String; 3],
}

impl LineChart {
    /// `label` says what it shows, for screen readers.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            points: Vec::new(),
            texts: [
                say("See the numbers", "Ver los números"),
                say("When", "Cuándo"),
                say("How many", "Cantidad"),
            ]
            .map(Into::into),
        }
    }
    /// Adds one on the right.
    pub fn point(mut self, name: impl Into<String>, value: u64) -> Self {
        self.points.push((name.into(), value));
        self
    }
    /// What opens the table with the numbers, and the headers of its columns.
    pub fn texts(
        mut self,
        open: impl Into<String>,
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        self.texts = [open.into(), name.into(), value.into()];
        self
    }

    pub(super) fn html(&self) -> Html {
        let highest = self.points.iter().map(|(_, value)| *value).max();
        let half = round_half(highest.unwrap_or(0).into());
        let top = half as f64 * 2.0;
        let last = self.points.len().saturating_sub(1);
        let x = |i: usize| {
            if last == 0 {
                50.0
            } else {
                i as f64 * 100.0 / last as f64
            }
        };
        let y = |value: u64| 100.0 - value as f64 * 100.0 / top;
        let line = self.points.iter().enumerate();
        let line: Vec<_> = line
            .map(|(i, (_, value))| format!("{:.2},{:.2}", x(i), y(*value)))
            .collect();
        // Each point answers from halfway to the ones next to it.
        let width = 100.0 / last.max(1) as f64;
        let [open, name, value] = &self.texts;
        let mut table = Table::new([name, value]);
        for (name, value) in &self.points {
            table = table.row([html! { (name) }, html! { (value) }]);
        }
        html! {
            div.line-chart {
                div.scale aria-hidden="true" { span { (half.saturating_mul(2)) } span { (half) } span { "0" } }
                svg viewBox="0 0 100 100" preserveAspectRatio="none" role="img" aria-label=(self.label) {
                    path.grid d="M0 0H100M0 50H100M0 100H100" {}
                    polyline points=(line.join(" ")) {}
                    @for (i, (name, value)) in self.points.iter().enumerate() {
                        g.last[i == last] {
                            title { (name) ": " (value) }
                            rect x=(format!("{:.2}", x(i) - width / 2.0)) width=(format!("{width:.2}")) height="100" {}
                            path.guide d=(format!("M{:.2} 0V100", x(i))) {}
                            // A line without length is a dot, which doesn't stretch with the drawing.
                            path.dot d=(format!("M{:.2} {:.2}h0", x(i), y(*value))) {}
                        }
                    }
                }
                div.ends aria-hidden="true" {
                    @if let Some((name, _)) = self.points.first() { span { (name) } }
                    @if last > 0 { span { (self.points[last].0) } }
                }
            }
            @if !self.points.is_empty() { (Details::new(open, table.to_html())) }
        }
    }
}

/// The lowest of 1, 2, 5, 10, 20, 50… whose double reaches the number.
pub(super) fn round_half(highest: u128) -> u128 {
    let mut size = 1u128;
    loop {
        for step in [1, 2, 5] {
            let half = size.saturating_mul(step);
            if half >= highest.div_ceil(2) {
                return half;
            }
        }
        size = size.saturating_mul(10);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_the_scale() {
        for (highest, half) in [
            (0, 1),
            (2, 1),
            (3, 2),
            (10, 5),
            (11, 10),
            (201, 200),
            (4000, 2000),
        ] {
            assert_eq!(round_half(highest), half, "{highest}");
        }
        assert!(round_half(u128::MAX) > u128::MAX / 2);
    }

    #[test]
    fn draws_any_number_of_points() {
        let empty = LineChart::new("Visits");
        assert!(empty.clone().html().into_string().contains("points=\"\""));
        let one = empty.point("<Mon>", 1);
        let html = one.clone().html().into_string();
        assert!(html.contains("points=\"50.00,50.00\"") && html.contains("&lt;Mon&gt;: 1"));
        let html = one.point("Tue", 0).point("Wed", 2).html().into_string();
        assert!(html.contains("points=\"0.00,50.00 50.00,100.00 100.00,0.00\""));
    }
}
